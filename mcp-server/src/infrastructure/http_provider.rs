use anyhow::{Context, Result};
use async_trait::async_trait;
use reqwest::Client;
use serde::{Deserialize, Serialize};

use crate::application::ports::model_provider::{ModelProvider, OnStreamLine};
use crate::domain::project::entities::ProviderConfig;

/// ModelProvider implementation for HTTP-based model APIs (vLLM, Ollama, OpenAI-compatible).
pub struct HttpProvider {
    client: Client,
    endpoint: String,
    api_key: Option<String>,
}

#[derive(Serialize)]
struct ChatRequest {
    model: String,
    messages: Vec<ChatMessage>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_tokens: Option<u32>,
    stream: bool,
}

#[derive(Serialize)]
struct ChatMessage {
    role: String,
    content: String,
}

#[derive(Deserialize)]
struct ChatResponse {
    choices: Vec<ChatChoice>,
    #[serde(default)]
    usage: Option<UsageInfo>,
}

#[derive(Deserialize)]
struct ChatChoice {
    message: ChatResponseMessage,
}

#[derive(Deserialize)]
struct ChatResponseMessage {
    content: String,
}

#[derive(Deserialize)]
pub struct UsageInfo {
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    pub total_tokens: u64,
}

/// Streaming SSE chunk from OpenAI-compatible API.
#[derive(Deserialize)]
struct StreamChunk {
    choices: Vec<StreamChoice>,
}

#[derive(Deserialize)]
struct StreamChoice {
    delta: StreamDelta,
}

#[derive(Deserialize)]
struct StreamDelta {
    #[serde(default)]
    content: Option<String>,
}

impl HttpProvider {
    pub fn new(endpoint: impl Into<String>, api_key: Option<String>) -> Self {
        let client = Client::builder()
            .timeout(std::time::Duration::from_secs(300))
            .build()
            .unwrap_or_default();
        Self {
            client,
            endpoint: endpoint.into(),
            api_key,
        }
    }

    pub fn from_provider_config(config: &ProviderConfig) -> Option<Self> {
        let endpoint = config.endpoint.as_ref()?;
        Some(Self::new(endpoint.clone(), config.api_key.clone()))
    }

    /// Execute with streaming, calling `on_chunk` for each text delta.
    pub async fn execute_streaming(
        &self,
        prompt: &str,
        system_prompt: &str,
        model_id: Option<&str>,
        on_chunk: impl Fn(&str),
    ) -> Result<String> {
        let model = model_id.unwrap_or("default");
        let mut messages = Vec::new();

        if !system_prompt.is_empty() {
            messages.push(ChatMessage {
                role: "system".to_string(),
                content: system_prompt.to_string(),
            });
        }
        messages.push(ChatMessage {
            role: "user".to_string(),
            content: prompt.to_string(),
        });

        let request = ChatRequest {
            model: model.to_string(),
            messages,
            max_tokens: Some(4096),
            stream: true,
        };

        let url = format!(
            "{}/v1/chat/completions",
            self.endpoint.trim_end_matches('/')
        );
        let mut req = self.client.post(&url).json(&request);

        if let Some(key) = &self.api_key {
            req = req.bearer_auth(key);
        }

        let resp = req.send().await.context("HTTP provider request failed")?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            anyhow::bail!(
                "HTTP provider returned {status}: {}",
                &body[..body.len().min(500)]
            );
        }

        let mut full_content = String::new();
        let body = resp.text().await.context("Failed to read response body")?;

        // Parse SSE stream
        for line in body.lines() {
            let line = line.trim();
            if line.is_empty() || line == "data: [DONE]" {
                continue;
            }
            if let Some(data) = line.strip_prefix("data: ") {
                if let Ok(chunk) = serde_json::from_str::<StreamChunk>(data) {
                    for choice in &chunk.choices {
                        if let Some(content) = &choice.delta.content {
                            on_chunk(content);
                            full_content.push_str(content);
                        }
                    }
                }
            }
        }

        // If streaming didn't work, try parsing as regular response
        if full_content.is_empty() {
            if let Ok(resp) = serde_json::from_str::<ChatResponse>(&body) {
                if let Some(choice) = resp.choices.first() {
                    full_content = choice.message.content.clone();
                }
            }
        }

        Ok(full_content)
    }
}

#[async_trait]
impl ModelProvider for HttpProvider {
    async fn execute(
        &self,
        prompt: &str,
        system_prompt: &str,
        model_id: Option<&str>,
    ) -> Result<String> {
        let model = model_id.unwrap_or("default");
        let mut messages = Vec::new();

        if !system_prompt.is_empty() {
            messages.push(ChatMessage {
                role: "system".to_string(),
                content: system_prompt.to_string(),
            });
        }
        messages.push(ChatMessage {
            role: "user".to_string(),
            content: prompt.to_string(),
        });

        let request = ChatRequest {
            model: model.to_string(),
            messages,
            max_tokens: Some(4096),
            stream: false,
        };

        let url = format!(
            "{}/v1/chat/completions",
            self.endpoint.trim_end_matches('/')
        );
        let mut req = self.client.post(&url).json(&request);

        if let Some(key) = &self.api_key {
            req = req.bearer_auth(key);
        }

        let resp = req.send().await.context("HTTP provider request failed")?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            anyhow::bail!(
                "HTTP provider returned {status}: {}",
                &body[..body.len().min(500)]
            );
        }

        let chat_resp: ChatResponse = resp.json().await.context("Failed to parse response")?;

        chat_resp
            .choices
            .first()
            .map(|c| c.message.content.clone())
            .context("No choices in HTTP provider response")
    }

    async fn execute_streaming(
        &self,
        prompt: &str,
        system_prompt: &str,
        model_id: Option<&str>,
        _cli_args: &[String],
        _workdir: &str,
        on_stdout: OnStreamLine,
    ) -> Result<(Vec<String>, Vec<String>, bool)> {
        let result = self
            .execute_streaming(prompt, system_prompt, model_id, |chunk| {
                on_stdout(chunk);
            })
            .await?;
        let lines: Vec<String> = result.lines().map(|l| l.to_string()).collect();
        Ok((lines, Vec::new(), true))
    }

    fn provider_name(&self) -> &str {
        "http-openai-compatible"
    }
}

/// Estimate token count from text length (rough: ~4 chars per token).
pub fn estimate_tokens(text: &str) -> u64 {
    (text.len() as u64 + 3) / 4
}

/// Estimate cost in USD for a given model and token counts.
pub fn estimate_cost(model_id: &str, tokens_in: u64, tokens_out: u64) -> f64 {
    // Rough pricing per 1K tokens (input/output)
    let (in_per_k, out_per_k) = match model_id {
        m if m.contains("opus") => (0.015, 0.075),
        m if m.contains("sonnet") => (0.003, 0.015),
        m if m.contains("haiku") => (0.00025, 0.00125),
        m if m.contains("gpt-4") => (0.01, 0.03),
        m if m.contains("gpt-3.5") => (0.0005, 0.0015),
        _ => (0.001, 0.002), // default for local/unknown models
    };
    (tokens_in as f64 * in_per_k / 1000.0) + (tokens_out as f64 * out_per_k / 1000.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn estimate_tokens_basic() {
        assert_eq!(estimate_tokens(""), 0);
        assert_eq!(estimate_tokens("hello world"), 3); // 11 chars / 4 ≈ 3
    }

    #[test]
    fn estimate_cost_models() {
        let cost = estimate_cost("claude-opus", 1000, 500);
        assert!(cost > 0.0);

        let cost_local = estimate_cost("llama-3", 1000, 500);
        assert!(cost_local > 0.0);
        assert!(cost_local < cost); // local should be cheaper
    }

    #[test]
    fn provider_name_is_correct() {
        let p = HttpProvider::new("http://localhost:8080", None);
        assert_eq!(p.provider_name(), "http-openai-compatible");
    }
}
