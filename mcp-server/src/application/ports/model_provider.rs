use anyhow::Result;
use async_trait::async_trait;

/// Abstraction over different model providers (CLI-based, HTTP-based, etc.).
#[async_trait]
pub trait ModelProvider: Send + Sync {
    /// Execute a prompt against the model and return the response text.
    async fn execute(
        &self,
        prompt: &str,
        system_prompt: &str,
        model_id: Option<&str>,
    ) -> Result<String>;

    /// Human-readable name for this provider (e.g. "claude-cli", "openai-http").
    fn provider_name(&self) -> &str;
}
