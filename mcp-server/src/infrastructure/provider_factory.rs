use std::sync::Arc;

use crate::application::ports::model_provider::ModelProvider;
use crate::application::usecases::task_execution::prompt_builder;
use crate::domain::project::entities::{Agent, ModelRoutingRule, ProviderType};
use crate::infrastructure::cli_provider::CliProvider;
use crate::infrastructure::health_checker::HealthChecker;
use crate::infrastructure::http_provider::HttpProvider;

/// Create a `ModelProvider` for the given agent, optionally using a routing rule
/// that specifies the provider type and config. When a `HealthChecker` is
/// provided, unhealthy HTTP endpoints will trigger fallback to CLI (or the
/// configured fallback_model).
pub fn create_provider(
    agent: &Agent,
    workdir: &str,
    routing_rule: Option<&ModelRoutingRule>,
    health_checker: Option<&Arc<HealthChecker>>,
) -> Arc<dyn ModelProvider> {
    let provider_type = routing_rule
        .and_then(|r| r.provider_type.as_ref())
        .cloned()
        .unwrap_or(ProviderType::Cli);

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
        let provider = create_provider(&agent, "/tmp", None, None);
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
        };
        let provider = create_provider(&agent, "/tmp", Some(&rule), None);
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
        };
        let provider = create_provider(&agent, "/tmp", Some(&rule), None);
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
        };
        let provider = create_provider(&agent, "/tmp", Some(&rule), Some(&checker));
        assert_eq!(provider.provider_name(), "claude-cli");
    }
}
