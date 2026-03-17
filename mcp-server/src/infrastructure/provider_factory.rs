use std::sync::Arc;

use crate::application::ports::model_provider::ModelProvider;
use crate::application::usecases::task_execution::difficulty_scorer::{DifficultyLevel, DifficultyScore};
use crate::application::usecases::task_execution::prompt_builder;
use crate::domain::project::entities::{Agent, ModelRoutingRule, ProviderType};
use crate::infrastructure::cli_provider::CliProvider;
use crate::infrastructure::health_checker::HealthChecker;
use crate::infrastructure::http_provider::HttpProvider;

/// Create a `ModelProvider` for the given agent, optionally using a routing rule
/// that specifies the provider type and config. When a `HealthChecker` is
/// provided, unhealthy HTTP endpoints will trigger fallback to CLI (or the
/// configured fallback_model).
///
/// When `difficulty` is provided, it influences provider selection:
/// - `Low` difficulty + healthy HTTP → prefer HTTP (self-hosted)
/// - `High`/`Critical` difficulty → prefer CLI (external model)
pub fn create_provider(
    agent: &Agent,
    workdir: &str,
    routing_rule: Option<&ModelRoutingRule>,
    health_checker: Option<&Arc<HealthChecker>>,
    difficulty: Option<&DifficultyScore>,
) -> Arc<dyn ModelProvider> {
    let base_provider_type = routing_rule
        .and_then(|r| r.provider_type.as_ref())
        .cloned()
        .unwrap_or(ProviderType::Cli);

    // Difficulty-based override: high/critical tasks prefer CLI (external),
    // low tasks prefer HTTP (self-hosted) if configured and healthy.
    let provider_type = match difficulty.map(|d| &d.level) {
        Some(DifficultyLevel::High | DifficultyLevel::Critical) => {
            if base_provider_type == ProviderType::Http {
                tracing::info!(
                    agent_id = %agent.id,
                    difficulty = ?difficulty.map(|d| &d.level),
                    "high-difficulty task: preferring CLI over HTTP"
                );
                ProviderType::Cli
            } else {
                base_provider_type
            }
        }
        Some(DifficultyLevel::Low) => {
            // For low difficulty, if we have HTTP config and it's healthy, prefer HTTP
            if base_provider_type == ProviderType::Cli && routing_rule.is_some() {
                let has_http_config = routing_rule
                    .and_then(|r| r.provider_config.as_ref())
                    .and_then(|c| c.endpoint.as_deref())
                    .is_some();
                let endpoint = routing_rule
                    .and_then(|r| r.provider_config.as_ref())
                    .and_then(|c| c.endpoint.as_deref());
                let is_healthy = match (health_checker, endpoint) {
                    (Some(hc), Some(ep)) => hc.is_healthy_sync(ep),
                    _ => false,
                };
                if has_http_config && is_healthy {
                    tracing::info!(
                        agent_id = %agent.id,
                        "low-difficulty task: preferring HTTP (self-hosted) over CLI"
                    );
                    ProviderType::Http
                } else {
                    base_provider_type
                }
            } else {
                base_provider_type
            }
        }
        _ => base_provider_type,
    };

    match provider_type {
        ProviderType::Cli => {
            let binary = prompt_builder::agent_type_to_binary(&agent.agent_type);
            Arc::new(CliProvider::new(binary, workdir))
        }
        ProviderType::Http => {
            let config = routing_rule.and_then(|r| r.provider_config.as_ref());
            let endpoint = config.and_then(|c| c.endpoint.as_deref());

            // Check health if checker is available and we have an endpoint
            let is_healthy = match (health_checker, endpoint) {
                (Some(hc), Some(ep)) => hc.is_healthy_sync(ep),
                _ => true, // No checker or no endpoint — assume healthy
            };

            if !is_healthy {
                let has_fallback = routing_rule
                    .and_then(|r| r.fallback_model.as_ref())
                    .is_some();

                if has_fallback {
                    tracing::warn!(
                        agent_id = %agent.id,
                        endpoint = ?endpoint,
                        "HTTP provider unhealthy, falling back to CLI (fallback_model configured)"
                    );
                    let binary = prompt_builder::agent_type_to_binary(&agent.agent_type);
                    return Arc::new(CliProvider::new(binary, workdir));
                }

                tracing::warn!(
                    agent_id = %agent.id,
                    endpoint = ?endpoint,
                    "HTTP provider unhealthy, no fallback configured — attempting HTTP anyway"
                );
            }

            match config.and_then(HttpProvider::from_provider_config) {
                Some(provider) => Arc::new(provider),
                None => {
                    tracing::warn!(
                        agent_id = %agent.id,
                        "HTTP provider config missing, falling back to CLI"
                    );
                    let binary = prompt_builder::agent_type_to_binary(&agent.agent_type);
                    Arc::new(CliProvider::new(binary, workdir))
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::project::entities::{AgentType, ProviderConfig};
    use chrono::Utc;

    fn test_agent() -> Agent {
        use crate::domain::project::entities::AgentRole;
        Agent {
            id: "a1".to_string(),
            department_id: "d1".to_string(),
            project_id: "p1".to_string(),
            name: "test".to_string(),
            agent_type: AgentType::Claude,
            role: AgentRole {
                name: "dev".to_string(),
                description: "developer".to_string(),
                capabilities: vec![],
            },
            model_override: None,
            is_active: true,
            created_at: Utc::now(),
            settings: Default::default(),
        }
    }

    #[test]
    fn default_creates_cli_provider() {
        let agent = test_agent();
        let provider = create_provider(&agent, "/tmp", None, None, None);
        assert_eq!(provider.provider_name(), "claude-cli");
    }

    #[test]
    fn http_without_config_falls_back_to_cli() {
        let agent = test_agent();
        let rule = ModelRoutingRule {
            preferred_model: "llama".to_string(),
            fallback_model: None,
            provider_type: Some(ProviderType::Http),
            provider_config: None,
            cost_weight: 0.0,
            max_cost_per_task: None,
        };
        let provider = create_provider(&agent, "/tmp", Some(&rule), None, None);
        assert_eq!(provider.provider_name(), "claude-cli");
    }

    #[test]
    fn http_with_config_creates_http_provider() {
        let agent = test_agent();
        let rule = ModelRoutingRule {
            preferred_model: "llama".to_string(),
            fallback_model: None,
            provider_type: Some(ProviderType::Http),
            provider_config: Some(ProviderConfig {
                endpoint: Some("http://localhost:8080".to_string()),
                api_key: None,
            }),
            cost_weight: 0.0,
            max_cost_per_task: None,
        };
        let provider = create_provider(&agent, "/tmp", Some(&rule), None, None);
        assert_eq!(provider.provider_name(), "http-openai-compatible");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn unhealthy_with_fallback_uses_cli() {
        let agent = test_agent();
        let checker = Arc::new(HealthChecker::new());
        // Register and check an unreachable endpoint so it's marked unhealthy
        checker
            .check_endpoint("test", "http://127.0.0.1:1")
            .await;

        let rule = ModelRoutingRule {
            preferred_model: "llama".to_string(),
            fallback_model: Some("claude-3".to_string()),
            provider_type: Some(ProviderType::Http),
            provider_config: Some(ProviderConfig {
                endpoint: Some("http://127.0.0.1:1".to_string()),
                api_key: None,
            }),
            cost_weight: 0.0,
            max_cost_per_task: None,
        };
        let provider = create_provider(&agent, "/tmp", Some(&rule), Some(&checker), None);
        assert_eq!(provider.provider_name(), "claude-cli");
    }

    #[test]
    fn high_difficulty_prefers_cli_over_http() {
        let agent = test_agent();
        let rule = ModelRoutingRule {
            preferred_model: "llama".to_string(),
            fallback_model: None,
            provider_type: Some(ProviderType::Http),
            provider_config: Some(ProviderConfig {
                endpoint: Some("http://localhost:8080".to_string()),
                api_key: None,
            }),
            cost_weight: 0.0,
            max_cost_per_task: None,
        };
        let difficulty = DifficultyScore {
            score: 0.8,
            level: DifficultyLevel::Critical,
            factors: vec!["test".into()],
        };
        let provider = create_provider(&agent, "/tmp", Some(&rule), None, Some(&difficulty));
        // High difficulty should override HTTP to CLI
        assert_eq!(provider.provider_name(), "claude-cli");
    }
}
