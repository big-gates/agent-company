use std::sync::Arc;

use crate::application::ports::model_provider::ModelProvider;
use crate::application::usecases::task_execution::prompt_builder;
use crate::domain::project::entities::{Agent, ModelRoutingRule, ProviderType};
use crate::infrastructure::cli_provider::CliProvider;
use crate::infrastructure::http_provider::HttpProvider;

/// Create a `ModelProvider` for the given agent, optionally using a routing rule
/// that specifies the provider type and config.
pub fn create_provider(
    agent: &Agent,
    workdir: &str,
    routing_rule: Option<&ModelRoutingRule>,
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
        let provider = create_provider(&agent, "/tmp", None);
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
        let provider = create_provider(&agent, "/tmp", Some(&rule));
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
        let provider = create_provider(&agent, "/tmp", Some(&rule));
        assert_eq!(provider.provider_name(), "http-openai-compatible");
    }
}
