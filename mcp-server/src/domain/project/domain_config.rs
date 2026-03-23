use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// DomainConfig — makes the platform domain-agnostic
// ---------------------------------------------------------------------------

/// Configuration defining what domain a department operates in.
/// This allows the same platform to support development, finance, legal, etc.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct DomainConfig {
    /// Domain type identifier: "development", "finance", "business", "legal", "marketing", etc.
    pub domain_type: String,
    /// Domain-specific tool definitions available to agents in this department.
    pub tool_definitions: Vec<ToolDefinition>,
    /// Agent persona templates suitable for this domain.
    pub persona_templates: Vec<PersonaTemplate>,
    /// Safety policy for this domain (risk boundaries).
    pub safety_policy: SafetyPolicy,
    /// Knowledge domains to search in RAG for this department.
    pub knowledge_domains: Vec<String>,
    /// Domain-specific system prompt additions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system_prompt_addendum: Option<String>,
}

impl Default for DomainConfig {
    fn default() -> Self {
        Self {
            domain_type: "development".to_string(),
            tool_definitions: Vec::new(),
            persona_templates: Vec::new(),
            safety_policy: SafetyPolicy::default(),
            knowledge_domains: vec!["technical".to_string()],
            system_prompt_addendum: None,
        }
    }
}

/// A tool that agents in a specific domain can use.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ToolDefinition {
    /// Tool name (e.g., "analyze_spreadsheet", "run_tests", "review_contract")
    pub name: String,
    /// Human-readable description of what the tool does.
    pub description: String,
    /// Input parameters schema (JSON Schema format).
    #[serde(default)]
    pub parameters: serde_json::Value,
    /// Whether this tool requires user confirmation before execution.
    #[serde(default)]
    pub requires_confirmation: bool,
    /// Risk level (0.0-1.0) for safety policy checks.
    #[serde(default)]
    pub risk_level: f64,
}

/// A persona template for agents in a specific domain.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct PersonaTemplate {
    /// Template name (e.g., "financial-analyst", "backend-developer", "auditor")
    pub name: String,
    /// Default role description for this persona.
    pub role_description: String,
    /// Default capabilities.
    #[serde(default)]
    pub capabilities: Vec<String>,
    /// Default system prompt for this persona.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_system_prompt: Option<String>,
}

/// Safety policy defining risk boundaries for a domain.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct SafetyPolicy {
    /// Maximum risk score for auto-execution in this domain (0.0-1.0).
    pub max_auto_risk: f64,
    /// Whether external network access is allowed.
    pub allow_network_access: bool,
    /// Whether file system writes outside workdir are allowed.
    pub allow_external_writes: bool,
    /// Categories of operations that require human review.
    pub review_required_categories: Vec<String>,
    /// Maximum cost per task for this domain.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_cost_per_task_usd: Option<f64>,
}

impl Default for SafetyPolicy {
    fn default() -> Self {
        Self {
            max_auto_risk: 0.5,
            allow_network_access: false,
            allow_external_writes: false,
            review_required_categories: vec!["security".to_string()],
            max_cost_per_task_usd: None,
        }
    }
}

// ---------------------------------------------------------------------------
// Predefined domain configs
// ---------------------------------------------------------------------------

impl DomainConfig {
    /// Create a development domain config.
    pub fn development() -> Self {
        Self {
            domain_type: "development".to_string(),
            tool_definitions: vec![
                ToolDefinition {
                    name: "run_tests".to_string(),
                    description: "Execute test suite for the project".to_string(),
                    parameters: serde_json::json!({}),
                    requires_confirmation: false,
                    risk_level: 0.1,
                },
                ToolDefinition {
                    name: "lint_code".to_string(),
                    description: "Run linters and formatters".to_string(),
                    parameters: serde_json::json!({}),
                    requires_confirmation: false,
                    risk_level: 0.0,
                },
                ToolDefinition {
                    name: "deploy".to_string(),
                    description: "Deploy to staging/production".to_string(),
                    parameters: serde_json::json!({}),
                    requires_confirmation: true,
                    risk_level: 0.8,
                },
            ],
            persona_templates: vec![
                PersonaTemplate {
                    name: "backend-developer".to_string(),
                    role_description: "Backend software developer".to_string(),
                    capabilities: vec!["api-design".into(), "database".into(), "testing".into()],
                    default_system_prompt: None,
                },
                PersonaTemplate {
                    name: "frontend-developer".to_string(),
                    role_description: "Frontend UI/UX developer".to_string(),
                    capabilities: vec!["react".into(), "css".into(), "accessibility".into()],
                    default_system_prompt: None,
                },
            ],
            safety_policy: SafetyPolicy {
                max_auto_risk: 0.5,
                allow_network_access: true,
                allow_external_writes: false,
                review_required_categories: vec!["security".into(), "devops".into()],
                max_cost_per_task_usd: None,
            },
            knowledge_domains: vec!["technical".to_string(), "operations".to_string()],
            system_prompt_addendum: None,
        }
    }

    /// Create a finance domain config.
    pub fn finance() -> Self {
        Self {
            domain_type: "finance".to_string(),
            tool_definitions: vec![
                ToolDefinition {
                    name: "analyze_spreadsheet".to_string(),
                    description: "Analyze financial spreadsheet data".to_string(),
                    parameters: serde_json::json!({"type": "object", "properties": {"data": {"type": "string"}}}),
                    requires_confirmation: false,
                    risk_level: 0.2,
                },
                ToolDefinition {
                    name: "check_calculation".to_string(),
                    description: "Verify financial calculations and formulas".to_string(),
                    parameters: serde_json::json!({}),
                    requires_confirmation: false,
                    risk_level: 0.1,
                },
                ToolDefinition {
                    name: "generate_report".to_string(),
                    description: "Generate financial reports (P&L, balance sheet, cash flow)".to_string(),
                    parameters: serde_json::json!({}),
                    requires_confirmation: false,
                    risk_level: 0.3,
                },
            ],
            persona_templates: vec![
                PersonaTemplate {
                    name: "financial-analyst".to_string(),
                    role_description: "Financial data analyst specializing in business metrics".to_string(),
                    capabilities: vec!["financial-analysis".into(), "data-modeling".into(), "reporting".into()],
                    default_system_prompt: Some("You are a financial analyst. Focus on accuracy, compliance, and clear communication of financial data. Always double-check calculations.".into()),
                },
                PersonaTemplate {
                    name: "auditor".to_string(),
                    role_description: "Internal auditor ensuring compliance and accuracy".to_string(),
                    capabilities: vec!["compliance".into(), "risk-assessment".into(), "audit-trails".into()],
                    default_system_prompt: Some("You are an auditor. Verify accuracy, check for compliance issues, and flag any discrepancies or risks.".into()),
                },
            ],
            safety_policy: SafetyPolicy {
                max_auto_risk: 0.3, // Finance is more conservative
                allow_network_access: false,
                allow_external_writes: false,
                review_required_categories: vec!["audit".into(), "compliance".into(), "reporting".into()],
                max_cost_per_task_usd: Some(5.0),
            },
            knowledge_domains: vec!["finance".to_string(), "governance".to_string()],
            system_prompt_addendum: Some(
                "Domain: Finance/Accounting. Prioritize accuracy and compliance. \
                 All financial figures must be verified. Flag any discrepancies immediately."
                    .to_string(),
            ),
        }
    }

    /// Create a legal domain config.
    pub fn legal() -> Self {
        Self {
            domain_type: "legal".to_string(),
            tool_definitions: vec![
                ToolDefinition {
                    name: "review_contract".to_string(),
                    description: "Review contract terms and flag issues".to_string(),
                    parameters: serde_json::json!({}),
                    requires_confirmation: false,
                    risk_level: 0.4,
                },
                ToolDefinition {
                    name: "check_compliance".to_string(),
                    description: "Check against regulatory requirements".to_string(),
                    parameters: serde_json::json!({}),
                    requires_confirmation: false,
                    risk_level: 0.3,
                },
                ToolDefinition {
                    name: "generate_legal_memo".to_string(),
                    description: "Generate legal memorandum (advisory, litigation, compliance)".to_string(),
                    parameters: serde_json::json!({"type": "object", "properties": {"topic": {"type": "string"}, "memo_type": {"type": "string"}}}),
                    requires_confirmation: false,
                    risk_level: 0.3,
                },
            ],
            persona_templates: vec![PersonaTemplate {
                name: "legal-reviewer".to_string(),
                role_description: "Legal document reviewer".to_string(),
                capabilities: vec!["contract-review".into(), "compliance".into()],
                default_system_prompt: Some("You are a legal reviewer. Analyze documents for legal risks, compliance issues, and contractual obligations.".into()),
            }],
            safety_policy: SafetyPolicy {
                max_auto_risk: 0.2,
                allow_network_access: false,
                allow_external_writes: false,
                review_required_categories: vec!["contract".into(), "compliance".into()],
                max_cost_per_task_usd: Some(10.0),
            },
            knowledge_domains: vec!["legal".to_string(), "governance".to_string()],
            system_prompt_addendum: Some(
                "Domain: Legal. Be precise with legal terminology. Flag all potential risks and liabilities."
                    .to_string(),
            ),
        }
    }

    /// Get a predefined domain config by type name.
    pub fn from_type(domain_type: &str) -> Self {
        match domain_type {
            "development" => Self::development(),
            "finance" => Self::finance(),
            "legal" => Self::legal(),
            _ => Self {
                domain_type: domain_type.to_string(),
                ..Default::default()
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_development() {
        let config = DomainConfig::default();
        assert_eq!(config.domain_type, "development");
    }

    #[test]
    fn finance_domain_has_tools() {
        let config = DomainConfig::finance();
        assert_eq!(config.domain_type, "finance");
        assert!(!config.tool_definitions.is_empty());
        assert!(
            config
                .tool_definitions
                .iter()
                .any(|t| t.name == "analyze_spreadsheet")
        );
    }

    #[test]
    fn from_type_returns_correct_domain() {
        let finance = DomainConfig::from_type("finance");
        assert_eq!(finance.domain_type, "finance");

        let unknown = DomainConfig::from_type("custom-domain");
        assert_eq!(unknown.domain_type, "custom-domain");
    }

    #[test]
    fn serde_roundtrip() {
        let config = DomainConfig::finance();
        let json = serde_json::to_string(&config).unwrap();
        let parsed: DomainConfig = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.domain_type, "finance");
        assert_eq!(parsed.tool_definitions.len(), config.tool_definitions.len());
    }
}
