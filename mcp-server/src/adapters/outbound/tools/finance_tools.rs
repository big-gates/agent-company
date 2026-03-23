use anyhow::Result;
use async_trait::async_trait;
use serde_json::json;

use crate::application::ports::tool_provider::{ToolInput, ToolProvider, ToolResult};

// ---------------------------------------------------------------------------
// FinanceToolProvider — finance-domain tool execution adapter
// ---------------------------------------------------------------------------

const TOOL_ANALYZE_SPREADSHEET: &str = "analyze_spreadsheet";
const TOOL_CHECK_CALCULATION: &str = "check_calculation";
const TOOL_GENERATE_REPORT: &str = "generate_report";

/// Finance-domain tool provider.
///
/// Delegates heavy analysis to LLM structured prompts and returns
/// structured JSON results that downstream consumers can parse.
pub struct FinanceToolProvider;

impl FinanceToolProvider {
    pub fn new() -> Self {
        Self
    }

    /// Analyze financial spreadsheet data and return a summary.
    ///
    /// Expected parameters:
    /// - `data`: array of financial records or a summary object
    /// - `analysis_type`: one of "ratio", "trend", "variance", "general"
    /// - `period` (optional): reporting period identifier
    async fn analyze_spreadsheet(&self, input: &ToolInput) -> Result<ToolResult> {
        let params = &input.parameters;

        let analysis_type = params
            .get("analysis_type")
            .and_then(|v| v.as_str())
            .unwrap_or("general");

        let period = params
            .get("period")
            .and_then(|v| v.as_str())
            .unwrap_or("current");

        let data = params.get("data");

        if data.is_none() {
            return Ok(ToolResult {
                success: false,
                output: "Missing required parameter: data".to_string(),
                data: None,
                error: Some("Missing required parameter: data".to_string()),
            });
        }

        // Build a structured prompt payload for LLM delegation.
        let prompt_payload = json!({
            "tool": TOOL_ANALYZE_SPREADSHEET,
            "instruction": format!(
                "Perform {} analysis on the provided financial data for period '{}'.",
                analysis_type, period
            ),
            "analysis_type": analysis_type,
            "period": period,
            "input_data": data,
            "output_format": {
                "summary": "string — high-level narrative",
                "metrics": "object — computed ratios or key figures",
                "findings": "array — notable observations",
                "recommendations": "array — suggested actions"
            }
        });

        Ok(ToolResult {
            success: true,
            output: format!(
                "Spreadsheet analysis ({}) prepared for LLM processing. Period: {}.",
                analysis_type, period
            ),
            data: Some(prompt_payload),
            error: None,
        })
    }

    /// Verify financial calculations for correctness.
    ///
    /// Expected parameters:
    /// - `expression`: the calculation expression or description
    /// - `expected_result`: the expected numeric result
    /// - `actual_result`: the actual numeric result to verify
    /// - `tolerance` (optional): acceptable deviation percentage (default 0.01)
    async fn check_calculation(&self, input: &ToolInput) -> Result<ToolResult> {
        let params = &input.parameters;

        let expression = params
            .get("expression")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown");

        let expected = params.get("expected_result").and_then(|v| v.as_f64());
        let actual = params.get("actual_result").and_then(|v| v.as_f64());
        let tolerance = params
            .get("tolerance")
            .and_then(|v| v.as_f64())
            .unwrap_or(0.01);

        match (expected, actual) {
            (Some(exp), Some(act)) => {
                let deviation = if exp.abs() > f64::EPSILON {
                    ((act - exp) / exp).abs()
                } else if act.abs() > f64::EPSILON {
                    1.0 // expected is zero but actual is not
                } else {
                    0.0 // both zero
                };

                let passed = deviation <= tolerance;

                let result_data = json!({
                    "tool": TOOL_CHECK_CALCULATION,
                    "expression": expression,
                    "expected": exp,
                    "actual": act,
                    "deviation_percent": (deviation * 100.0),
                    "tolerance_percent": (tolerance * 100.0),
                    "passed": passed,
                    "status": if passed { "PASS" } else { "FAIL" }
                });

                Ok(ToolResult {
                    success: true,
                    output: format!(
                        "Calculation check {}: deviation {:.4}% (tolerance {:.4}%)",
                        if passed { "PASSED" } else { "FAILED" },
                        deviation * 100.0,
                        tolerance * 100.0
                    ),
                    data: Some(result_data),
                    error: None,
                })
            }
            _ => Ok(ToolResult {
                success: false,
                output:
                    "Missing required parameters: expected_result and actual_result must be numeric"
                        .to_string(),
                data: None,
                error: Some(
                    "Both expected_result and actual_result must be provided as numbers"
                        .to_string(),
                ),
            }),
        }
    }

    /// Generate a financial report structure.
    ///
    /// Expected parameters:
    /// - `report_type`: one of "pnl", "balance_sheet", "cash_flow", "variance"
    /// - `period`: reporting period (e.g., "2026-Q1", "2026-03")
    /// - `data` (optional): financial data to populate the report
    /// - `include_analysis` (optional): whether to include ratio analysis (default true)
    async fn generate_report(&self, input: &ToolInput) -> Result<ToolResult> {
        let params = &input.parameters;

        let report_type = params
            .get("report_type")
            .and_then(|v| v.as_str())
            .unwrap_or("pnl");

        let period = params
            .get("period")
            .and_then(|v| v.as_str())
            .unwrap_or("current");

        let include_analysis = params
            .get("include_analysis")
            .and_then(|v| v.as_bool())
            .unwrap_or(true);

        let data = params.get("data");

        let template = match report_type {
            "pnl" => json!({
                "statement": "profit_and_loss",
                "sections": ["revenue", "cogs", "gross_profit", "operating_expenses",
                             "operating_income", "other_income_expense", "net_income"]
            }),
            "balance_sheet" => json!({
                "statement": "balance_sheet",
                "sections": ["current_assets", "non_current_assets", "current_liabilities",
                             "non_current_liabilities", "equity"]
            }),
            "cash_flow" => json!({
                "statement": "cash_flow",
                "sections": ["operating", "investing", "financing",
                             "net_change", "beginning_cash", "ending_cash"]
            }),
            "variance" => json!({
                "statement": "variance_report",
                "sections": ["budget", "actual", "variance_amount",
                             "variance_percent", "materiality", "explanations"]
            }),
            _ => json!({
                "statement": report_type,
                "sections": ["custom"]
            }),
        };

        let prompt_payload = json!({
            "tool": TOOL_GENERATE_REPORT,
            "instruction": format!(
                "Generate a {} report for period '{}'. {}",
                report_type,
                period,
                if include_analysis {
                    "Include ratio analysis and key insights."
                } else {
                    "Data only, no additional analysis."
                }
            ),
            "report_type": report_type,
            "period": period,
            "template": template,
            "include_analysis": include_analysis,
            "input_data": data,
            "output_format": {
                "report": "object — populated report template",
                "validation": "object — cross-check results",
                "insights": "array — key observations (if analysis requested)"
            }
        });

        Ok(ToolResult {
            success: true,
            output: format!(
                "Report generation ({}) prepared for LLM processing. Period: {}.",
                report_type, period
            ),
            data: Some(prompt_payload),
            error: None,
        })
    }
}

impl Default for FinanceToolProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl ToolProvider for FinanceToolProvider {
    fn domain_type(&self) -> &str {
        "finance"
    }

    fn available_tools(&self) -> Vec<String> {
        vec![
            TOOL_ANALYZE_SPREADSHEET.to_string(),
            TOOL_CHECK_CALCULATION.to_string(),
            TOOL_GENERATE_REPORT.to_string(),
        ]
    }

    async fn execute_tool(&self, input: &ToolInput) -> Result<ToolResult> {
        match input.tool_name.as_str() {
            TOOL_ANALYZE_SPREADSHEET => self.analyze_spreadsheet(input).await,
            TOOL_CHECK_CALCULATION => self.check_calculation(input).await,
            TOOL_GENERATE_REPORT => self.generate_report(input).await,
            other => Ok(ToolResult {
                success: false,
                output: format!("Unknown finance tool: {}", other),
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

    fn make_provider() -> FinanceToolProvider {
        FinanceToolProvider::new()
    }

    #[test]
    fn test_domain_type() {
        let p = make_provider();
        assert_eq!(p.domain_type(), "finance");
    }

    #[test]
    fn test_available_tools() {
        let p = make_provider();
        let tools = p.available_tools();
        assert_eq!(tools.len(), 3);
        assert!(tools.contains(&"analyze_spreadsheet".to_string()));
        assert!(tools.contains(&"check_calculation".to_string()));
        assert!(tools.contains(&"generate_report".to_string()));
    }

    #[test]
    fn test_supports_tool() {
        let p = make_provider();
        assert!(p.supports_tool("analyze_spreadsheet"));
        assert!(p.supports_tool("check_calculation"));
        assert!(p.supports_tool("generate_report"));
        assert!(!p.supports_tool("nonexistent"));
    }

    #[tokio::test]
    async fn test_analyze_spreadsheet_missing_data() {
        let p = make_provider();
        let input = ToolInput {
            tool_name: "analyze_spreadsheet".to_string(),
            parameters: json!({"analysis_type": "ratio"}),
            workdir: None,
        };
        let result = p.execute_tool(&input).await.unwrap();
        assert!(!result.success);
        assert!(result.error.is_some());
    }

    #[tokio::test]
    async fn test_analyze_spreadsheet_success() {
        let p = make_provider();
        let input = ToolInput {
            tool_name: "analyze_spreadsheet".to_string(),
            parameters: json!({
                "analysis_type": "ratio",
                "period": "2026-Q1",
                "data": {"revenue": 100000, "cogs": 60000}
            }),
            workdir: None,
        };
        let result = p.execute_tool(&input).await.unwrap();
        assert!(result.success);
        assert!(result.data.is_some());
        let data = result.data.unwrap();
        assert_eq!(data["tool"], "analyze_spreadsheet");
        assert_eq!(data["analysis_type"], "ratio");
    }

    #[tokio::test]
    async fn test_check_calculation_pass() {
        let p = make_provider();
        let input = ToolInput {
            tool_name: "check_calculation".to_string(),
            parameters: json!({
                "expression": "Revenue - COGS = Gross Profit",
                "expected_result": 40000.0,
                "actual_result": 40000.0
            }),
            workdir: None,
        };
        let result = p.execute_tool(&input).await.unwrap();
        assert!(result.success);
        let data = result.data.unwrap();
        assert_eq!(data["passed"], true);
        assert_eq!(data["status"], "PASS");
    }

    #[tokio::test]
    async fn test_check_calculation_fail() {
        let p = make_provider();
        let input = ToolInput {
            tool_name: "check_calculation".to_string(),
            parameters: json!({
                "expression": "Total Assets = Liabilities + Equity",
                "expected_result": 500000.0,
                "actual_result": 480000.0,
                "tolerance": 0.01
            }),
            workdir: None,
        };
        let result = p.execute_tool(&input).await.unwrap();
        assert!(result.success);
        let data = result.data.unwrap();
        assert_eq!(data["passed"], false);
        assert_eq!(data["status"], "FAIL");
    }

    #[tokio::test]
    async fn test_check_calculation_missing_params() {
        let p = make_provider();
        let input = ToolInput {
            tool_name: "check_calculation".to_string(),
            parameters: json!({"expression": "test"}),
            workdir: None,
        };
        let result = p.execute_tool(&input).await.unwrap();
        assert!(!result.success);
    }

    #[tokio::test]
    async fn test_generate_report_pnl() {
        let p = make_provider();
        let input = ToolInput {
            tool_name: "generate_report".to_string(),
            parameters: json!({
                "report_type": "pnl",
                "period": "2026-03"
            }),
            workdir: None,
        };
        let result = p.execute_tool(&input).await.unwrap();
        assert!(result.success);
        let data = result.data.unwrap();
        assert_eq!(data["report_type"], "pnl");
        assert_eq!(data["template"]["statement"], "profit_and_loss");
    }

    #[tokio::test]
    async fn test_generate_report_balance_sheet() {
        let p = make_provider();
        let input = ToolInput {
            tool_name: "generate_report".to_string(),
            parameters: json!({
                "report_type": "balance_sheet",
                "period": "2026-Q1",
                "include_analysis": false
            }),
            workdir: None,
        };
        let result = p.execute_tool(&input).await.unwrap();
        assert!(result.success);
        let data = result.data.unwrap();
        assert_eq!(data["template"]["statement"], "balance_sheet");
        assert_eq!(data["include_analysis"], false);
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
