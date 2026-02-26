use std::{env, time::Duration};

use async_trait::async_trait;
use reqwest::Client;
use serde_json::{Value, json};
use tracing::warn;

use crate::application::{
    errors::ApplicationError,
    ports::outbound::{LlmGenerationInput, LlmPort},
};

const DEFAULT_OPENAI_RESPONSES_URL: &str = "https://api.openai.com/v1/responses";
const DEFAULT_MODEL: &str = "gpt-4.1-mini";
const DEFAULT_MAX_OUTPUT_TOKENS: u32 = 1_024;
const DEFAULT_MAX_OUTPUT_CHARS: usize = 1_600;

#[derive(Debug, Clone)]
pub struct OpenAiLlmAdapter {
    client: Client,
    base_url: String,
    model: String,
    timeout_ms: u64,
    max_output_tokens: u32,
    max_output_chars: usize,
    api_key: Option<String>,
}

impl OpenAiLlmAdapter {
    pub fn from_env() -> Self {
        let base_url = env::var("AGENT_COMPANY_OPENAI_BASE_URL")
            .unwrap_or_else(|_| DEFAULT_OPENAI_RESPONSES_URL.to_string());
        let model =
            env::var("AGENT_COMPANY_LLM_MODEL").unwrap_or_else(|_| DEFAULT_MODEL.to_string());
        let timeout_ms = env::var("AGENT_COMPANY_LLM_TIMEOUT_MS")
            .ok()
            .and_then(|value| value.parse::<u64>().ok())
            .unwrap_or(8_000);
        let max_output_tokens = env::var("AGENT_COMPANY_LLM_MAX_OUTPUT_TOKENS")
            .ok()
            .and_then(|value| value.parse::<u32>().ok())
            .filter(|value| *value >= 64)
            .unwrap_or(DEFAULT_MAX_OUTPUT_TOKENS);
        let max_output_chars = env::var("AGENT_COMPANY_LLM_MAX_OUTPUT_CHARS")
            .ok()
            .and_then(|value| value.parse::<usize>().ok())
            .map(|value| if value == 0 { usize::MAX } else { value })
            .unwrap_or(DEFAULT_MAX_OUTPUT_CHARS);

        let api_key = env::var("OPENAI_API_KEY").ok().and_then(|value| {
            let trimmed = value.trim().to_string();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            }
        });

        Self {
            client: Client::new(),
            base_url,
            model,
            timeout_ms,
            max_output_tokens,
            max_output_chars,
            api_key,
        }
    }

    fn build_system_prompt(&self, input: &LlmGenerationInput) -> String {
        [
            "당신은 Virtual AI Agent Company의 실행 에이전트이다.".to_string(),
            format!("role-prompt-version: {}", input.role_prompt_version),
            input.role_prompt.clone(),
            "반드시 한국어로 실행 가능한 진행 메시지를 작성한다.".to_string(),
            "단계(stage), 다음 행동, 핵심 리스크를 빠뜨리지 말고 실행 가능한 메시지로 작성한다."
                .to_string(),
            "민감정보/시크릿/API 키/개인정보는 절대 출력하지 않는다.".to_string(),
        ]
        .join(" ")
    }

    fn build_user_prompt(&self, input: &LlmGenerationInput) -> String {
        [
            format!("stage: {}", input.stage),
            format!("stage-intent: {}", input.stage_intent),
            format!("role: {}", input.role),
            format!("agent: {}", input.agent),
            format!("workdir: {}", input.workdir),
            format!("operating-mode: {}", input.operating_mode),
            format!("risk-level: {}", input.risk_level),
            format!("policy-hash: {}", input.policy_hash),
            format!("work-id: {}", input.work_id),
            format!("title: {}", input.title),
            format!("dod: {}", input.dod_summary),
            "guideline excerpt:".to_string(),
            input.guideline_excerpt.clone(),
        ]
        .join("\n")
    }

    fn extract_response_text(payload: &Value) -> Option<String> {
        if let Some(text) = payload.get("output_text").and_then(Value::as_str) {
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }

        let output = payload.get("output")?.as_array()?;
        for item in output {
            let Some(content) = item.get("content").and_then(Value::as_array) else {
                continue;
            };

            for block in content {
                let block_type = block.get("type").and_then(Value::as_str);
                let text = block.get("text").and_then(Value::as_str);
                if block_type == Some("output_text") {
                    let Some(text) = text else {
                        continue;
                    };
                    let trimmed = text.trim();
                    if !trimmed.is_empty() {
                        return Some(trimmed.to_string());
                    }
                }
            }
        }

        None
    }
}

#[async_trait]
impl LlmPort for OpenAiLlmAdapter {
    fn is_enabled(&self) -> bool {
        self.api_key.is_some()
    }

    fn model_name(&self) -> String {
        self.model.clone()
    }

    async fn generate_stage_message(
        &self,
        input: LlmGenerationInput,
    ) -> Result<Option<String>, ApplicationError> {
        let Some(api_key) = self.api_key.as_ref() else {
            return Ok(None);
        };

        let system_prompt = self.build_system_prompt(&input);
        let user_prompt = self.build_user_prompt(&input);

        let request_body = json!({
            "model": self.model,
            "temperature": 0.3,
            "max_output_tokens": self.max_output_tokens,
            "input": [
                {
                    "role": "system",
                    "content": [{ "type": "input_text", "text": system_prompt }]
                },
                {
                    "role": "user",
                    "content": [{ "type": "input_text", "text": user_prompt }]
                }
            ]
        });

        let response = self
            .client
            .post(&self.base_url)
            .timeout(Duration::from_millis(self.timeout_ms))
            .header("Content-Type", "application/json")
            .bearer_auth(api_key)
            .json(&request_body)
            .send()
            .await
            .map_err(|error| ApplicationError::External(error.to_string()))?;

        if !response.status().is_success() {
            warn!(status = %response.status(), "llm response status is not success");
            return Ok(None);
        }

        let payload = response
            .json::<Value>()
            .await
            .map_err(|error| ApplicationError::External(error.to_string()))?;

        let Some(text) = Self::extract_response_text(&payload) else {
            return Ok(None);
        };

        let limited = limit_output_chars(&text, self.max_output_chars);
        Ok(Some(limited))
    }
}

fn limit_output_chars(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        return text.to_string();
    }

    text.chars().take(max_chars).collect::<String>()
}
