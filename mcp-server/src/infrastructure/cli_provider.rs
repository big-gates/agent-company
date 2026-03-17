use anyhow::{Context, Result};
use async_trait::async_trait;
use tokio::io::AsyncBufReadExt;
use tokio::process::Command;

use crate::application::ports::model_provider::{ModelProvider, OnStreamLine};

/// ModelProvider implementation that wraps CLI-based agents (claude, codex, gemini).
pub struct CliProvider {
    binary: String,
    workdir: String,
    extra_args: Vec<String>,
}

impl CliProvider {
    pub fn new(binary: impl Into<String>, workdir: impl Into<String>) -> Self {
        Self {
            binary: binary.into(),
            workdir: workdir.into(),
            extra_args: Vec::new(),
        }
    }

    pub fn with_extra_args(mut self, args: Vec<String>) -> Self {
        self.extra_args = args;
        self
    }
}

#[async_trait]
impl ModelProvider for CliProvider {
    async fn execute(
        &self,
        prompt: &str,
        system_prompt: &str,
        model_id: Option<&str>,
    ) -> Result<String> {
        let mut args: Vec<String> = Vec::new();

        // Build args based on the binary type
        match self.binary.as_str() {
            "claude" => {
                args.push("--print".to_string());
                if !system_prompt.is_empty() {
                    args.push("--system".to_string());
                    args.push(system_prompt.to_string());
                }
                if let Some(model) = model_id {
                    args.push("--model".to_string());
                    args.push(model.to_string());
                }
                args.push(prompt.to_string());
            }
            _ => {
                // codex, gemini: combined prompt
                let combined = if system_prompt.is_empty() {
                    prompt.to_string()
                } else {
                    format!("{system_prompt}\n\n---\n\n{prompt}")
                };
                args.push(combined);
            }
        }

        args.extend(self.extra_args.iter().cloned());

        let output = Command::new(&self.binary)
            .args(&args)
            .current_dir(&self.workdir)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .output()
            .await
            .with_context(|| format!("Failed to spawn CLI provider: {}", self.binary))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            anyhow::bail!(
                "CLI provider {} exited with code {}: {}",
                self.binary,
                output.status.code().unwrap_or(-1),
                stderr.chars().take(500).collect::<String>()
            );
        }

        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        Ok(stdout)
    }

    async fn execute_streaming(
        &self,
        _prompt: &str,
        _system_prompt: &str,
        _model_id: Option<&str>,
        cli_args: &[String],
        workdir: &str,
        on_stdout: OnStreamLine,
    ) -> Result<(Vec<String>, Vec<String>, bool)> {
        spawn_cli_streaming(&self.binary, cli_args, workdir, on_stdout).await
    }

    fn provider_name(&self) -> &str {
        match self.binary.as_str() {
            "claude" => "claude-cli",
            "codex" => "codex-cli",
            "gemini" => "gemini-cli",
            _ => "unknown-cli",
        }
    }
}

/// Spawn a CLI agent and stream output line-by-line through a callback.
/// Returns (stdout_lines, stderr_lines, exit_success).
pub async fn spawn_cli_streaming(
    binary: &str,
    args: &[String],
    workdir: &str,
    on_stdout: impl Fn(&str) + Send + 'static,
) -> Result<(Vec<String>, Vec<String>, bool)> {
    let mut child = Command::new(binary)
        .args(args)
        .current_dir(workdir)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .with_context(|| format!("Failed to spawn {binary}"))?;

    let stdout = child.stdout.take().context("No stdout")?;
    let stderr = child.stderr.take().context("No stderr")?;

    let stdout_handle = tokio::spawn(async move {
        let mut reader = tokio::io::BufReader::new(stdout).lines();
        let mut lines = Vec::new();
        while let Ok(Some(line)) = reader.next_line().await {
            on_stdout(&line);
            lines.push(line);
        }
        lines
    });

    let stderr_handle = tokio::spawn(async move {
        let mut reader = tokio::io::BufReader::new(stderr).lines();
        let mut lines = Vec::new();
        while let Ok(Some(line)) = reader.next_line().await {
            lines.push(line);
        }
        lines
    });

    let status = child
        .wait()
        .await
        .context("Failed to wait for CLI process")?;
    let stdout_lines = stdout_handle.await.unwrap_or_default();
    let stderr_lines = stderr_handle.await.unwrap_or_default();

    Ok((stdout_lines, stderr_lines, status.success()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_provider_name() {
        let p = CliProvider::new("claude", "/tmp");
        assert_eq!(p.provider_name(), "claude-cli");

        let p2 = CliProvider::new("codex", "/tmp");
        assert_eq!(p2.provider_name(), "codex-cli");
    }
}
