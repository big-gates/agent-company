use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Proposal
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Proposal {
    pub id: String,
    pub project_id: String,
    pub source_department_id: String,
    pub source_agent_id: String,
    #[serde(default)]
    pub target_department_ids: Vec<String>,
    pub title: String,
    pub description: String,
    pub reason: String,
    pub estimated_impact: Impact,
    #[serde(default)]
    pub proposal_kind: ProposalKind,
    #[serde(default)]
    pub category: ProposalCategory,
    #[serde(default)]
    pub origin: ProposalOrigin,
    #[serde(default = "default_confidence_score")]
    pub confidence_score: f64,
    #[serde(default)]
    pub risk_score: f64,
    #[serde(default)]
    pub estimated_effort: EstimatedEffort,
    #[serde(default)]
    pub source_signals: Vec<OpportunitySignal>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub execution_plan_summary: Option<String>,
    #[serde(default)]
    pub suggested_task_count: u32,
    #[serde(default)]
    pub requires_user_review: bool,
    #[serde(default)]
    pub cli_enriched: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub fingerprint: String,
    pub status: ProposalStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_comment: Option<String>,
    pub created_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewed_at: Option<DateTime<Utc>>,
}

// ---------------------------------------------------------------------------
// ProposalStatus
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProposalStatus {
    Pending,
    Approved,
    Rejected,
    InProgress,
    Completed,
    Failed,
}

// ---------------------------------------------------------------------------
// Impact
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Impact {
    #[default]
    Low,
    Medium,
    High,
    Critical,
}

impl Impact {
    /// Whether this impact level should be auto-approved at the given autonomy level.
    pub fn should_auto_approve(&self, autonomy_level: u8) -> bool {
        match autonomy_level {
            0 => false,
            1 => matches!(self, Impact::Low),
            2 => matches!(self, Impact::Low | Impact::Medium),
            3 => matches!(self, Impact::Low | Impact::Medium | Impact::High),
            _ => true, // level 4+: approve everything including Critical
        }
    }
}

// ---------------------------------------------------------------------------
// Opportunity metadata
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProposalKind {
    #[default]
    Task,
    Epic,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProposalCategory {
    #[default]
    General,
    Bugfix,
    TestGap,
    Refactor,
    Docs,
    Dependency,
    Performance,
    Reliability,
    CrossDeptFollowUp,
    ProductImprovement,
    OpsOptimization,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProposalOrigin {
    #[default]
    Manual,
    Patrol,
    TaskFailure,
    TaskCompletion,
    SharedContext,
    RuntimeMonitoring,
    LearningInsight,
    UserExploration,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EstimatedEffort {
    #[default]
    Small,
    Medium,
    Large,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct OpportunitySignal {
    pub signal_type: String,
    pub severity: Impact,
    pub summary: String,
    #[serde(default)]
    pub origin: ProposalOrigin,
    #[serde(default)]
    pub suggested_category: ProposalCategory,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metric_value: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub threshold: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub related_department_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub related_task_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub related_proposal_id: Option<String>,
}

impl Default for OpportunitySignal {
    fn default() -> Self {
        Self {
            signal_type: String::new(),
            severity: Impact::Low,
            summary: String::new(),
            origin: ProposalOrigin::Manual,
            suggested_category: ProposalCategory::General,
            metric_value: None,
            threshold: None,
            related_department_id: None,
            related_task_id: None,
            related_proposal_id: None,
        }
    }
}

fn default_confidence_score() -> f64 {
    0.5
}

pub fn infer_proposal_category(title: &str, description: &str) -> ProposalCategory {
    let text = format!("{} {}", title, description).to_ascii_lowercase();

    let matches_any = |words: &[&str]| words.iter().any(|word| text.contains(word));

    if matches_any(&["bug", "fix", "failure", "retry", "crash", "error", "broken"]) {
        ProposalCategory::Bugfix
    } else if matches_any(&["test", "coverage", "assert", "spec", "qa", "flaky"]) {
        ProposalCategory::TestGap
    } else if matches_any(&["refactor", "cleanup", "restructure", "debt"]) {
        ProposalCategory::Refactor
    } else if matches_any(&["docs", "documentation", "readme", "guide"]) {
        ProposalCategory::Docs
    } else if matches_any(&["dependency", "upgrade", "package", "cargo", "pyproject"]) {
        ProposalCategory::Dependency
    } else if matches_any(&["performance", "latency", "slow", "bundle", "optimiz"]) {
        ProposalCategory::Performance
    } else if matches_any(&["reliability", "incident", "stability", "blocked", "queue"]) {
        ProposalCategory::Reliability
    } else if matches_any(&["context", "shared", "follow-up", "api", "schema", "cross"]) {
        ProposalCategory::CrossDeptFollowUp
    } else if matches_any(&["product", "ux", "improvement", "enhancement"]) {
        ProposalCategory::ProductImprovement
    } else if matches_any(&["approval", "workflow", "ops", "backlog", "stale"]) {
        ProposalCategory::OpsOptimization
    } else {
        ProposalCategory::General
    }
}

/// Calculate a risk score (0.0-1.0) based on proposal attributes.
pub fn calculate_risk_score(proposal: &Proposal) -> f64 {
    if proposal.risk_score > 0.0 {
        return proposal.risk_score.min(1.0);
    }

    let impact_score: f64 = match proposal.estimated_impact {
        Impact::Low => 0.1,
        Impact::Medium => 0.4,
        Impact::High => 0.7,
        Impact::Critical => 0.95,
    };

    // Factor in the number of target departments
    let dept_factor: f64 = match proposal.target_department_ids.len() {
        0..=1 => 1.0,
        2 => 1.1,
        3 => 1.2,
        _ => 1.3,
    };

    (impact_score * dept_factor).min(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proposal_status_serde() {
        let status = ProposalStatus::InProgress;
        let json = serde_json::to_string(&status).unwrap();
        assert_eq!(json, r#""in_progress""#);

        let parsed: ProposalStatus = serde_json::from_str(r#""pending""#).unwrap();
        assert_eq!(parsed, ProposalStatus::Pending);
    }

    #[test]
    fn impact_serde() {
        let impact = Impact::High;
        let json = serde_json::to_string(&impact).unwrap();
        assert_eq!(json, r#""high""#);

        let parsed: Impact = serde_json::from_str(r#""critical""#).unwrap();
        assert_eq!(parsed, Impact::Critical);
    }

    #[test]
    fn proposal_serde_roundtrip() {
        let proposal = Proposal {
            id: "prop-001".into(),
            project_id: "proj-001".into(),
            source_department_id: "dept-backend".into(),
            source_agent_id: "agent-001".into(),
            target_department_ids: vec!["dept-frontend".into(), "dept-qa".into()],
            title: "API schema change".into(),
            description: "Update user endpoint response shape".into(),
            reason: "Frontend needs additional fields".into(),
            estimated_impact: Impact::Medium,
            proposal_kind: ProposalKind::Task,
            category: ProposalCategory::CrossDeptFollowUp,
            origin: ProposalOrigin::SharedContext,
            confidence_score: 0.82,
            risk_score: 0.44,
            estimated_effort: EstimatedEffort::Medium,
            source_signals: vec![OpportunitySignal {
                signal_type: "schema_change".into(),
                severity: Impact::High,
                summary: "Schema updated".into(),
                origin: ProposalOrigin::SharedContext,
                suggested_category: ProposalCategory::CrossDeptFollowUp,
                metric_value: None,
                threshold: None,
                related_department_id: Some("dept-frontend".into()),
                related_task_id: None,
                related_proposal_id: None,
            }],
            execution_plan_summary: Some("Update frontend consumers and regression tests".into()),
            suggested_task_count: 2,
            requires_user_review: true,
            cli_enriched: false,
            fingerprint: "cross-dept-followup".into(),
            status: ProposalStatus::Pending,
            user_comment: None,
            created_at: Utc::now(),
            reviewed_at: None,
        };
        let json = serde_json::to_string(&proposal).unwrap();
        let parsed: Proposal = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.id, proposal.id);
        assert_eq!(parsed.status, ProposalStatus::Pending);
        assert_eq!(parsed.estimated_impact, Impact::Medium);
        assert_eq!(parsed.target_department_ids.len(), 2);
        assert_eq!(parsed.proposal_kind, ProposalKind::Task);
        assert_eq!(parsed.category, ProposalCategory::CrossDeptFollowUp);
        assert_eq!(parsed.suggested_task_count, 2);
    }

    #[test]
    fn impact_auto_approve_levels() {
        // Level 0: nothing auto-approved
        assert!(!Impact::Low.should_auto_approve(0));
        assert!(!Impact::Critical.should_auto_approve(0));

        // Level 1: Low only
        assert!(Impact::Low.should_auto_approve(1));
        assert!(!Impact::Medium.should_auto_approve(1));

        // Level 2: Low + Medium
        assert!(Impact::Low.should_auto_approve(2));
        assert!(Impact::Medium.should_auto_approve(2));
        assert!(!Impact::High.should_auto_approve(2));

        // Level 3: Low + Medium + High
        assert!(Impact::High.should_auto_approve(3));
        assert!(!Impact::Critical.should_auto_approve(3));

        // Level 4: everything
        assert!(Impact::Critical.should_auto_approve(4));
    }

    #[test]
    fn infer_category_detects_test_gap_keywords() {
        let category = infer_proposal_category(
            "Audit flaky tests",
            "Coverage is dropping and several flaky tests need investigation",
        );
        assert_eq!(category, ProposalCategory::TestGap);
    }

    #[test]
    fn explicit_risk_score_takes_precedence() {
        let proposal = Proposal {
            id: "p1".into(),
            project_id: "proj-1".into(),
            source_department_id: "dept-1".into(),
            source_agent_id: "agent-1".into(),
            target_department_ids: vec!["dept-2".into()],
            title: "Runtime reliability improvement".into(),
            description: "Investigate blocked tasks".into(),
            reason: "Queue pressure is increasing".into(),
            estimated_impact: Impact::High,
            proposal_kind: ProposalKind::Task,
            category: ProposalCategory::Reliability,
            origin: ProposalOrigin::RuntimeMonitoring,
            confidence_score: 0.76,
            risk_score: 0.33,
            estimated_effort: EstimatedEffort::Medium,
            source_signals: vec![],
            execution_plan_summary: None,
            suggested_task_count: 1,
            requires_user_review: true,
            cli_enriched: false,
            fingerprint: String::new(),
            status: ProposalStatus::Pending,
            user_comment: None,
            created_at: Utc::now(),
            reviewed_at: None,
        };

        assert_eq!(calculate_risk_score(&proposal), 0.33);
    }
}
