use anyhow::Result;
use async_trait::async_trait;

/// Callback for streaming output line-by-line.
pub type OnStreamLine = Box<dyn Fn(&str) + Send + Sync + 'static>;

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

    /// Execute a prompt with streaming output.
    /// Returns (stdout_lines, stderr_lines, success).
    /// Default implementation delegates to `execute()` without real streaming.
    async fn execute_streaming(
        &self,
        prompt: &str,
        system_prompt: &str,
        model_id: Option<&str>,
        _cli_args: &[String],
        _workdir: &str,
        on_stdout: OnStreamLine,
    ) -> Result<(Vec<String>, Vec<String>, bool)> {
        let result = self.execute(prompt, system_prompt, model_id).await?;
        for line in result.lines() {
            on_stdout(line);
        }
        let lines: Vec<String> = result.lines().map(|l| l.to_string()).collect();
        Ok((lines, Vec::new(), true))
    }

    /// Human-readable name for this provider (e.g. "claude-cli", "openai-http").
    fn provider_name(&self) -> &str;
}
