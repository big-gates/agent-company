use anyhow::Result;
use async_trait::async_trait;
use serde_json::json;

use crate::application::ports::tool_provider::{ToolInput, ToolProvider, ToolResult};

const TOOL_REVIEW_CONTRACT: &str = "review_contract";
const TOOL_CHECK_COMPLIANCE: &str = "check_compliance";
const TOOL_GENERATE_LEGAL_MEMO: &str = "generate_legal_memo";

pub struct LegalToolProvider;

impl LegalToolProvider {
    pub fn new() -> Self {
        Self
    }

    async fn review_contract(&self, input: &ToolInput) -> Result<ToolResult> {
        let params = &input.parameters;
        let contract_text = params.get("contract_text").and_then(|v| v.as_str());
        let review_type = params
            .get("review_type")
            .and_then(|v| v.as_str())
            .unwrap_or("general");

        if contract_text.is_none() {
            return Ok(ToolResult {
                success: false,
                output: "Missing required parameter: contract_text".to_string(),
                data: None,
                error: Some("Missing required parameter: contract_text".to_string()),
            });
        }

        let prompt_payload = json!({
            "tool": TOOL_REVIEW_CONTRACT,
            "instruction": format!(
                "Review the following contract with focus on '{}' aspects. Identify risks, obligations, and key terms.",
                review_type
            ),
            "review_type": review_type,
            "contract_text": contract_text,
            "output_format": {
                "summary": "string — high-level contract overview",
                "risks": "array — identified legal risks with severity",
                "obligations": "array — key obligations for each party",
                "key_terms": "array — notable terms and conditions",
                "recommendations": "array — suggested modifications or actions"
            }
        });

        Ok(ToolResult {
            success: true,
            output: format!(
                "Contract review ({}) prepared for LLM processing.",
                review_type
            ),
            data: Some(prompt_payload),
            error: None,
        })
    }

    async fn check_compliance(&self, input: &ToolInput) -> Result<ToolResult> {
        let params = &input.parameters;
        let document = params.get("document").and_then(|v| v.as_str());
        let regulation = params
            .get("regulation")
            .and_then(|v| v.as_str())
            .unwrap_or("general");
        let jurisdiction = params
            .get("jurisdiction")
            .and_then(|v| v.as_str())
            .unwrap_or("default");

        if document.is_none() {
            return Ok(ToolResult {
                success: false,
                output: "Missing required parameter: document".to_string(),
                data: None,
                error: Some("Missing required parameter: document".to_string()),
            });
        }

        let prompt_payload = json!({
            "tool": TOOL_CHECK_COMPLIANCE,
            "instruction": format!(
                "Check the document for compliance with '{}' regulations in '{}' jurisdiction.",
                regulation, jurisdiction
            ),
            "regulation": regulation,
            "jurisdiction": jurisdiction,
            "document": document,
            "output_format": {
                "compliant": "boolean — overall compliance status",
                "findings": "array — specific compliance findings",
                "gaps": "array — identified compliance gaps",
                "remediation": "array — suggested remediation steps",
                "risk_level": "string — overall risk assessment (low/medium/high/critical)"
            }
        });

        Ok(ToolResult {
            success: true,
            output: format!(
                "Compliance check ({}, {}) prepared for LLM processing.",
                regulation, jurisdiction
            ),
            data: Some(prompt_payload),
            error: None,
        })
    }

    async fn generate_legal_memo(&self, input: &ToolInput) -> Result<ToolResult> {
        let params = &input.parameters;
        let topic = params
            .get("topic")
            .and_then(|v| v.as_str())
            .unwrap_or("general");
        let memo_type = params
            .get("memo_type")
            .and_then(|v| v.as_str())
            .unwrap_or("advisory");
        let facts = params.get("facts");

        let template = match memo_type {
            "advisory" => json!({
                "memo_type": "advisory",
                "sections": ["question_presented", "brief_answer", "facts", "discussion", "conclusion", "recommendations"]
            }),
            "litigation" => json!({
                "memo_type": "litigation",
                "sections": ["case_summary", "legal_issues", "applicable_law", "analysis", "strategy", "next_steps"]
            }),
            "compliance" => json!({
                "memo_type": "compliance",
                "sections": ["regulatory_framework", "current_status", "gaps", "remediation_plan", "timeline", "responsible_parties"]
            }),
            _ => json!({
                "memo_type": memo_type,
                "sections": ["introduction", "analysis", "conclusion"]
            }),
        };

        let prompt_payload = json!({
            "tool": TOOL_GENERATE_LEGAL_MEMO,
            "instruction": format!(
                "Generate a {} legal memorandum on the topic: '{}'.",
                memo_type, topic
            ),
            "topic": topic,
            "memo_type": memo_type,
            "template": template,
            "facts": facts,
            "output_format": {
                "memo": "object — populated memo template",
                "citations": "array — relevant legal citations",
                "caveats": "array — limitations and caveats"
            }
        });

        Ok(ToolResult {
            success: true,
            output: format!(
                "Legal memo ({}) prepared for LLM processing. Topic: {}.",
                memo_type, topic
            ),
            data: Some(prompt_payload),
            error: None,
        })
    }
}

impl Default for LegalToolProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl ToolProvider for LegalToolProvider {
    fn domain_type(&self) -> &str {
        "legal"
    }

    fn available_tools(&self) -> Vec<String> {
        vec![
            TOOL_REVIEW_CONTRACT.to_string(),
            TOOL_CHECK_COMPLIANCE.to_string(),
            TOOL_GENERATE_LEGAL_MEMO.to_string(),
        ]
    }

    async fn execute_tool(&self, input: &ToolInput) -> Result<ToolResult> {
        match input.tool_name.as_str() {
            TOOL_REVIEW_CONTRACT => self.review_contract(input).await,
            TOOL_CHECK_COMPLIANCE => self.check_compliance(input).await,
            TOOL_GENERATE_LEGAL_MEMO => self.generate_legal_memo(input).await,
            other => Ok(ToolResult {
                success: false,
                output: format!("Unknown legal tool: {}", other),
                data: None,
                error: Some(format!(
                    "Tool '{}' is not supported. Available: {}",
                    other,
                    self.available_tools().join(", ")
                )),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_provider() -> LegalToolProvider {
        LegalToolProvider::new()
    }

    #[test]
    fn test_domain_type() {
        let p = make_provider();
        assert_eq!(p.domain_type(), "legal");
    }

    #[test]
    fn test_available_tools() {
        let p = make_provider();
        let tools = p.available_tools();
        assert_eq!(tools.len(), 3);
        assert!(tools.contains(&"review_contract".to_string()));
        assert!(tools.contains(&"check_compliance".to_string()));
        assert!(tools.contains(&"generate_legal_memo".to_string()));
    }

    #[test]
    fn test_supports_tool() {
        let p = make_provider();
        assert!(p.supports_tool("review_contract"));
        assert!(p.supports_tool("check_compliance"));
        assert!(p.supports_tool("generate_legal_memo"));
        assert!(!p.supports_tool("nonexistent"));
    }

    #[tokio::test]
    async fn test_review_contract_missing_text() {
        let p = make_provider();
        let input = ToolInput {
            tool_name: "review_contract".to_string(),
            parameters: json!({"review_type": "ip"}),
            workdir: None,
        };
        let result = p.execute_tool(&input).await.unwrap();
        assert!(!result.success);
        assert!(result.error.is_some());
    }

    #[tokio::test]
    async fn test_review_contract_success() {
        let p = make_provider();
        let input = ToolInput {
            tool_name: "review_contract".to_string(),
            parameters: json!({
                "review_type": "ip",
                "contract_text": "This agreement grants exclusive license..."
            }),
            workdir: None,
        };
        let result = p.execute_tool(&input).await.unwrap();
        assert!(result.success);
        assert!(result.data.is_some());
        let data = result.data.unwrap();
        assert_eq!(data["tool"], "review_contract");
    }

    #[tokio::test]
    async fn test_check_compliance_missing_document() {
        let p = make_provider();
        let input = ToolInput {
            tool_name: "check_compliance".to_string(),
            parameters: json!({"regulation": "gdpr"}),
            workdir: None,
        };
        let result = p.execute_tool(&input).await.unwrap();
        assert!(!result.success);
    }

    #[tokio::test]
    async fn test_check_compliance_success() {
        let p = make_provider();
        let input = ToolInput {
            tool_name: "check_compliance".to_string(),
            parameters: json!({
                "regulation": "gdpr",
                "jurisdiction": "eu",
                "document": "Privacy policy: We collect user data..."
            }),
            workdir: None,
        };
        let result = p.execute_tool(&input).await.unwrap();
        assert!(result.success);
        let data = result.data.unwrap();
        assert_eq!(data["regulation"], "gdpr");
    }

    #[tokio::test]
    async fn test_generate_legal_memo() {
        let p = make_provider();
        let input = ToolInput {
            tool_name: "generate_legal_memo".to_string(),
            parameters: json!({
                "topic": "IP Assignment Agreement",
                "memo_type": "advisory"
            }),
            workdir: None,
        };
        let result = p.execute_tool(&input).await.unwrap();
        assert!(result.success);
        let data = result.data.unwrap();
        assert_eq!(data["memo_type"], "advisory");
        assert_eq!(data["template"]["memo_type"], "advisory");
    }

    #[tokio::test]
    async fn test_unknown_tool() {
        let p = make_provider();
        let input = ToolInput {
            tool_name: "nonexistent_tool".to_string(),
            parameters: json!({}),
            workdir: None,
        };
        let result = p.execute_tool(&input).await.unwrap();
        assert!(!result.success);
        assert!(result.error.is_some());
    }
}
