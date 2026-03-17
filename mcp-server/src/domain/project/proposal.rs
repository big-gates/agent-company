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

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Impact {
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

/// Calculate a risk score (0.0-1.0) based on proposal attributes.
pub fn calculate_risk_score(proposal: &Proposal) -> f64 {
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
}
