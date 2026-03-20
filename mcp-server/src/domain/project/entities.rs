use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::PathBuf;
use std::str::FromStr;

use super::domain_config::DomainConfig;

// ---------------------------------------------------------------------------
// Project
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    #[serde(default)]
    pub settings: ProjectSettings,
}

// ---------------------------------------------------------------------------
// ProjectSettings
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjectSettings {
    pub auto_approve_proposals: bool,
    pub cross_department_sharing: bool,
    pub notification_level: NotificationLevel,
    pub orchestrator: OrchestratorConfig,
    /// Autonomy level (0-4): 0=manual, 1=result-only approval, 2=threshold, 3=auto-with-review, 4=full-auto
    pub autonomy_level: u8,
    /// Risk score threshold (0.0-1.0). Proposals with risk above this are held for review even if auto_approve is on.
    #[serde(default = "default_risk_threshold")]
    pub risk_score_threshold: f64,
    /// Model routing rules keyed by task category
    #[serde(default, skip_serializing_if = "std::collections::HashMap::is_empty")]
    pub model_routing: std::collections::HashMap<String, ModelRoutingRule>,
    /// Auto-execution policy for Level 3+ autonomy
    #[serde(default)]
    pub auto_execution_policy: AutoExecutionPolicy,
    /// GitHub integration config
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub github_config: Option<GitHubConfig>,
    /// Shadow mode config for Phase D model comparison
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow_mode: Option<ShadowModeConfig>,
    /// Budget configuration for cost management
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget_config: Option<BudgetConfig>,
    /// Auto-apply routing recommendations from shadow analysis
    #[serde(default)]
    pub auto_apply_recommendations: bool,
    /// Enable routing optimizer for cost-aware model selection
    #[serde(default)]
    pub optimizer_enabled: bool,
    /// Automatically apply routing suggestions from learning feedback loop
    #[serde(default)]
    pub auto_apply_learning_feedback: bool,
    /// Escalation policy for retry-exhausted tasks
    #[serde(default)]
    pub escalation_policy: EscalationPolicy,
    /// Background development opportunity detection settings
    #[serde(default)]
    pub opportunity_scan: OpportunityScanConfig,
}

fn default_risk_threshold() -> f64 {
    0.6
}

impl Default for ProjectSettings {
    fn default() -> Self {
        Self {
            auto_approve_proposals: false,
            cross_department_sharing: true,
            notification_level: NotificationLevel::Important,
            orchestrator: OrchestratorConfig::default(),
            autonomy_level: 0,
            risk_score_threshold: default_risk_threshold(),
            model_routing: std::collections::HashMap::new(),
            auto_execution_policy: AutoExecutionPolicy::default(),
            github_config: None,
            shadow_mode: None,
            budget_config: None,
            auto_apply_recommendations: false,
            optimizer_enabled: false,
            auto_apply_learning_feedback: false,
            escalation_policy: EscalationPolicy::default(),
            opportunity_scan: OpportunityScanConfig::default(),
        }
    }
}

// ---------------------------------------------------------------------------
// OpportunityScan
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct OpportunityScanConfig {
    pub enabled: bool,
    #[serde(default = "default_opportunity_scan_interval")]
    pub interval_sec: u64,
    #[serde(default = "default_true")]
    pub include_runtime_events: bool,
    #[serde(default = "default_true")]
    pub include_shared_contexts: bool,
    #[serde(default = "default_true")]
    pub include_learning_insights: bool,
}

impl OpportunityScanConfig {
    pub fn normalized_interval_sec(&self) -> u64 {
        self.interval_sec.max(30)
    }
}

impl Default for OpportunityScanConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            interval_sec: default_opportunity_scan_interval(),
            include_runtime_events: true,
            include_shared_contexts: true,
            include_learning_insights: true,
        }
    }
}

fn default_opportunity_scan_interval() -> u64 {
    300
}

fn default_true() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct OpportunityScanStatus {
    pub project_id: String,
    pub last_scanned_at: Option<DateTime<Utc>>,
    pub last_scan_candidates: usize,
    pub last_scan_created: usize,
}

impl OpportunityScanStatus {
    pub fn empty(project_id: impl Into<String>) -> Self {
        Self {
            project_id: project_id.into(),
            last_scanned_at: None,
            last_scan_candidates: 0,
            last_scan_created: 0,
        }
    }
}

impl Default for OpportunityScanStatus {
    fn default() -> Self {
        Self::empty(String::new())
    }
}

// ---------------------------------------------------------------------------
// ModelRoutingRule
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ModelRoutingRule {
    pub preferred_model: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_type: Option<ProviderType>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provider_config: Option<ProviderConfig>,
    /// Weight for cost factor in routing decisions (0.0-1.0, default 0.0)
    #[serde(default)]
    pub cost_weight: f64,
    /// Maximum cost per task in USD (optional)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_cost_per_task: Option<f64>,
}

// ---------------------------------------------------------------------------
// ProviderType
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProviderType {
    Cli,
    Http,
}

impl Default for ProviderType {
    fn default() -> Self {
        Self::Cli
    }
}

// ---------------------------------------------------------------------------
// ProviderConfig
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ProviderConfig {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub endpoint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key: Option<String>,
}

// ---------------------------------------------------------------------------
// GitHubConfig
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GitHubConfig {
    /// Repository in "owner/repo" format
    pub repo: String,
    pub token: String,
    #[serde(default = "default_poll_interval")]
    pub poll_interval_sec: u64,
    /// Maps issue label → department_id
    #[serde(default)]
    pub label_routing: std::collections::HashMap<String, String>,
}

fn default_poll_interval() -> u64 {
    300
}

// ---------------------------------------------------------------------------
// ShadowModeConfig
// ---------------------------------------------------------------------------

/// Configuration for shadow mode: run tasks against both the primary model
/// and a shadow (candidate) model in parallel, recording quality comparison.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ShadowModeConfig {
    pub enabled: bool,
    /// Model ID for the shadow model (e.g., "llama-3-70b")
    pub shadow_model_id: String,
    /// Provider config for the shadow model
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shadow_provider_config: Option<ProviderConfig>,
    /// Fraction of tasks to shadow (0.0-1.0, default 0.1)
    #[serde(default = "default_shadow_sample_rate")]
    pub sample_rate: f64,
}

fn default_shadow_sample_rate() -> f64 {
    0.1
}

// ---------------------------------------------------------------------------
// BudgetConfig
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct BudgetConfig {
    pub monthly_limit_usd: Option<f64>,
    pub per_task_limit_usd: Option<f64>,
    pub alert_threshold_pct: f64,
    pub enforcement_mode: BudgetEnforcementMode,
}

impl Default for BudgetConfig {
    fn default() -> Self {
        Self {
            monthly_limit_usd: None,
            per_task_limit_usd: None,
            alert_threshold_pct: 0.8,
            enforcement_mode: BudgetEnforcementMode::Soft,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BudgetEnforcementMode {
    Soft,
    Hard,
}

// ---------------------------------------------------------------------------
// EscalationPolicy
// ---------------------------------------------------------------------------

/// Policy for escalating tasks when retries are exhausted.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct EscalationPolicy {
    /// Whether escalation is enabled (default: false).
    pub enabled: bool,
    /// Maximum retries before escalation kicks in (default: 3, same as max_retries).
    pub max_retries_before_escalation: u32,
    /// Model tier to escalate to (e.g., "claude-opus-4-0-20250514" for harder tasks).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub escalation_model_tier: Option<String>,
    /// Whether to create a cross-department escalation task.
    pub cross_department_escalation: bool,
    /// Target department for cross-department escalation (if None, auto-detect).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_department_id: Option<String>,
}

impl Default for EscalationPolicy {
    fn default() -> Self {
        Self {
            enabled: false,
            max_retries_before_escalation: 3,
            escalation_model_tier: None,
            cross_department_escalation: false,
            target_department_id: None,
        }
    }
}

// ---------------------------------------------------------------------------
// AutoExecutionPolicy
// ---------------------------------------------------------------------------

/// Policy controlling when tasks can be auto-executed without user approval.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AutoExecutionPolicy {
    /// Maximum risk score for auto-execution (0.0-1.0)
    pub max_auto_risk: f64,
    /// Task categories allowed for auto-execution
    pub allowed_categories: Vec<String>,
}

impl Default for AutoExecutionPolicy {
    fn default() -> Self {
        Self {
            max_auto_risk: 0.3,
            allowed_categories: vec!["bug".into(), "test".into(), "docs".into()],
        }
    }
}

// ---------------------------------------------------------------------------
// OrchestratorConfig
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct OrchestratorConfig {
    pub enabled: bool,
    pub agent_type: AgentType,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_override: Option<String>,
}

impl Default for OrchestratorConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            agent_type: AgentType::Claude,
            model_override: None,
        }
    }
}

// ---------------------------------------------------------------------------
// NotificationLevel
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NotificationLevel {
    All,
    Important,
    Critical,
    None,
}

// ---------------------------------------------------------------------------
// Department
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Department {
    pub id: String,
    pub project_id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub category: DepartmentCategory,
    pub workdir: PathBuf,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    #[serde(default)]
    pub settings: DepartmentSettings,
}

// ---------------------------------------------------------------------------
// DepartmentCategory
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DepartmentCategory {
    Backend,
    Frontend,
    Mobile,
    Ml,
    DevOps,
    Qa,
    Finance,
    Business,
    Design,
    Marketing,
    Legal,
    Hr,
    Custom(String),
}

impl fmt::Display for DepartmentCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Backend => write!(f, "backend"),
            Self::Frontend => write!(f, "frontend"),
            Self::Mobile => write!(f, "mobile"),
            Self::Ml => write!(f, "ml"),
            Self::DevOps => write!(f, "devops"),
            Self::Qa => write!(f, "qa"),
            Self::Finance => write!(f, "finance"),
            Self::Business => write!(f, "business"),
            Self::Design => write!(f, "design"),
            Self::Marketing => write!(f, "marketing"),
            Self::Legal => write!(f, "legal"),
            Self::Hr => write!(f, "hr"),
            Self::Custom(name) => write!(f, "{name}"),
        }
    }
}

impl FromStr for DepartmentCategory {
    type Err = std::convert::Infallible;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(match s.to_ascii_lowercase().as_str() {
            "backend" => Self::Backend,
            "frontend" => Self::Frontend,
            "mobile" => Self::Mobile,
            "ml" => Self::Ml,
            "devops" => Self::DevOps,
            "qa" => Self::Qa,
            "finance" => Self::Finance,
            "business" => Self::Business,
            "design" => Self::Design,
            "marketing" => Self::Marketing,
            "legal" => Self::Legal,
            "hr" => Self::Hr,
            other => Self::Custom(other.to_string()),
        })
    }
}

// ---------------------------------------------------------------------------
// DepartmentSettings
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct DepartmentSettings {
    pub tech_stack: Vec<String>,
    pub rag_enabled: bool,
    pub max_agents: u32,
    pub execution_timeout_sec: u64,
    /// Whether to search code index for task context
    #[serde(default)]
    pub enable_code_search: bool,
    /// Budget configuration for department-level cost management
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget_config: Option<BudgetConfig>,
    /// Department-level model routing overrides (category → rule)
    #[serde(default, skip_serializing_if = "std::collections::HashMap::is_empty")]
    pub model_routing: std::collections::HashMap<String, ModelRoutingRule>,
    /// Domain configuration (development, finance, legal, etc.)
    #[serde(default)]
    pub domain_config: DomainConfig,
}

impl Default for DepartmentSettings {
    fn default() -> Self {
        Self {
            tech_stack: Vec::new(),
            rag_enabled: true,
            max_agents: 5,
            execution_timeout_sec: 0, // 0 = no timeout (unlimited)
            enable_code_search: false,
            budget_config: None,
            model_routing: std::collections::HashMap::new(),
            domain_config: DomainConfig::default(),
        }
    }
}

// ---------------------------------------------------------------------------
// Agent (new multi-project agent model)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Agent {
    pub id: String,
    pub department_id: String,
    pub project_id: String,
    pub name: String,
    pub agent_type: AgentType,
    pub role: AgentRole,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model_override: Option<String>,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    #[serde(default)]
    pub settings: AgentSettings,
}

// ---------------------------------------------------------------------------
// AgentType
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentType {
    Claude,
    Codex,
    Gemini,
}

impl fmt::Display for AgentType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Claude => write!(f, "claude"),
            Self::Codex => write!(f, "codex"),
            Self::Gemini => write!(f, "gemini"),
        }
    }
}

impl FromStr for AgentType {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.to_ascii_lowercase().as_str() {
            "claude" => Ok(Self::Claude),
            "codex" => Ok(Self::Codex),
            "gemini" => Ok(Self::Gemini),
            other => Err(format!("unknown agent type: {other}")),
        }
    }
}

// ---------------------------------------------------------------------------
// AgentRole
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AgentRole {
    pub name: String,
    pub description: String,
    #[serde(default)]
    pub capabilities: Vec<String>,
}

// ---------------------------------------------------------------------------
// AgentSettings
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AgentSettings {
    pub extra_cli_args: Option<String>,
    pub custom_system_prompt: Option<String>,
    pub auto_execute: bool,
    pub max_concurrent_tasks: u32,
}

impl Default for AgentSettings {
    fn default() -> Self {
        Self {
            extra_cli_args: None,
            custom_system_prompt: None,
            auto_execute: true,
            max_concurrent_tasks: 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn department_category_display_roundtrip() {
        let cases = [
            (DepartmentCategory::Backend, "backend"),
            (DepartmentCategory::Frontend, "frontend"),
            (DepartmentCategory::Ml, "ml"),
            (DepartmentCategory::DevOps, "devops"),
            (DepartmentCategory::Hr, "hr"),
            (DepartmentCategory::Custom("data-eng".into()), "data-eng"),
        ];
        for (cat, expected) in &cases {
            assert_eq!(cat.to_string(), *expected);
        }
    }

    #[test]
    fn department_category_from_str_case_insensitive() {
        assert_eq!(
            "BACKEND".parse::<DepartmentCategory>().unwrap(),
            DepartmentCategory::Backend
        );
        assert_eq!(
            "DevOps".parse::<DepartmentCategory>().unwrap(),
            DepartmentCategory::DevOps
        );
        assert_eq!(
            "unknown-dept".parse::<DepartmentCategory>().unwrap(),
            DepartmentCategory::Custom("unknown-dept".into())
        );
    }

    #[test]
    fn agent_type_display_and_from_str() {
        for (input, expected) in [
            ("claude", AgentType::Claude),
            ("CODEX", AgentType::Codex),
            ("Gemini", AgentType::Gemini),
        ] {
            assert_eq!(input.parse::<AgentType>().unwrap(), expected);
        }
        assert!("unknown".parse::<AgentType>().is_err());
    }

    #[test]
    fn agent_type_serde_lowercase() {
        let val = AgentType::Claude;
        let json = serde_json::to_string(&val).unwrap();
        assert_eq!(json, r#""claude""#);

        let parsed: AgentType = serde_json::from_str(r#""gemini""#).unwrap();
        assert_eq!(parsed, AgentType::Gemini);
    }

    #[test]
    fn project_settings_defaults() {
        let settings = ProjectSettings::default();
        assert!(!settings.auto_approve_proposals);
        assert!(settings.cross_department_sharing);
        assert_eq!(settings.notification_level, NotificationLevel::Important);
        assert!(settings.orchestrator.enabled);
        assert_eq!(settings.orchestrator.agent_type, AgentType::Claude);
        assert!(settings.orchestrator.model_override.is_none());
        assert_eq!(settings.autonomy_level, 0);
    }

    #[test]
    fn orchestrator_config_serde_roundtrip() {
        let config = OrchestratorConfig {
            enabled: true,
            agent_type: AgentType::Gemini,
            model_override: Some("gemini-2.0-flash".into()),
        };
        let json = serde_json::to_string(&config).unwrap();
        let parsed: OrchestratorConfig = serde_json::from_str(&json).unwrap();
        assert!(parsed.enabled);
        assert_eq!(parsed.agent_type, AgentType::Gemini);
        assert_eq!(parsed.model_override.unwrap(), "gemini-2.0-flash");
    }

    #[test]
    fn orchestrator_config_defaults_when_missing() {
        let json = r#"{"auto_approve_proposals":false,"cross_department_sharing":true,"notification_level":"important"}"#;
        let settings: ProjectSettings = serde_json::from_str(json).unwrap();
        assert!(settings.orchestrator.enabled);
        assert_eq!(settings.orchestrator.agent_type, AgentType::Claude);
        assert_eq!(settings.autonomy_level, 0);
    }

    #[test]
    fn department_settings_defaults() {
        let settings = DepartmentSettings::default();
        assert!(settings.tech_stack.is_empty());
        assert!(settings.rag_enabled);
        assert_eq!(settings.max_agents, 5);
        assert_eq!(settings.execution_timeout_sec, 0);
    }

    #[test]
    fn agent_settings_defaults() {
        let settings = AgentSettings::default();
        assert!(settings.extra_cli_args.is_none());
        assert!(settings.custom_system_prompt.is_none());
        assert!(settings.auto_execute);
        assert_eq!(settings.max_concurrent_tasks, 1);
    }

    #[test]
    fn project_serde_roundtrip() {
        let project = Project {
            id: "proj-001".into(),
            name: "Test Project".into(),
            description: Some("A test".into()),
            created_at: Utc::now(),
            updated_at: Utc::now(),
            settings: ProjectSettings::default(),
        };
        let json = serde_json::to_string(&project).unwrap();
        let parsed: Project = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.id, project.id);
        assert_eq!(parsed.name, project.name);
    }

    #[test]
    fn department_serde_roundtrip() {
        let dept = Department {
            id: "dept-001".into(),
            project_id: "proj-001".into(),
            name: "Backend Team".into(),
            description: None,
            category: DepartmentCategory::Backend,
            workdir: PathBuf::from("/tmp/backend"),
            created_at: Utc::now(),
            updated_at: Utc::now(),
            settings: DepartmentSettings::default(),
        };
        let json = serde_json::to_string(&dept).unwrap();
        let parsed: Department = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.id, dept.id);
        assert_eq!(parsed.category, DepartmentCategory::Backend);
    }

    #[test]
    fn agent_serde_roundtrip() {
        let agent = Agent {
            id: "agent-001".into(),
            department_id: "dept-001".into(),
            project_id: "proj-001".into(),
            name: "Claude Worker".into(),
            agent_type: AgentType::Claude,
            role: AgentRole {
                name: "backend-dev".into(),
                description: "Backend developer".into(),
                capabilities: vec!["rust".into(), "api-design".into()],
            },
            model_override: None,
            is_active: true,
            created_at: Utc::now(),
            settings: AgentSettings::default(),
        };
        let json = serde_json::to_string(&agent).unwrap();
        let parsed: Agent = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.id, agent.id);
        assert_eq!(parsed.agent_type, AgentType::Claude);
        assert!(parsed.is_active);
    }
}
