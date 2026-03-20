use anyhow::Result;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// ToolProvider port — domain-agnostic tool execution
// ---------------------------------------------------------------------------

/// Result of executing a domain-specific tool.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolResult {
    /// Whether the tool execution succeeded.
    pub success: bool,
    /// Output or result of the tool execution.
    pub output: String,
    /// Structured data output (optional, tool-specific).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<serde_json::Value>,
    /// Error message if execution failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Input for tool execution.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolInput {
    /// Name of the tool to execute.
    pub tool_name: String,
    /// Input parameters (tool-specific).
    pub parameters: serde_json::Value,
    /// Working directory for the tool.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workdir: Option<String>,
}

/// Port for domain-specific tool execution.
///
/// Each domain (development, finance, legal, etc.) implements this trait
/// to provide its own set of tools that agents can use.
#[async_trait]
pub trait ToolProvider: Send + Sync {
    /// Domain type this provider handles (e.g., "development", "finance").
    fn domain_type(&self) -> &str;

    /// List available tools for this domain.
    fn available_tools(&self) -> Vec<String>;

    /// Execute a tool by name with the given input.
    async fn execute_tool(&self, input: &ToolInput) -> Result<ToolResult>;

    /// Check if this provider can handle a specific tool.
    fn supports_tool(&self, tool_name: &str) -> bool {
        self.available_tools().contains(&tool_name.to_string())
    }
}
