use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// AgentProfile — performance profile per agent
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AgentProfile {
    pub agent_id: String,
    pub department_id: String,
    pub project_id: String,
    /// Success rate per task category (0.0-1.0)
    #[serde(default)]
    pub success_rate_by_category: HashMap<String, f64>,
    /// Average duration in seconds per task category
    #[serde(default)]
    pub avg_duration_by_category: HashMap<String, u64>,
    /// Total tasks completed per category
    #[serde(default)]
    pub total_tasks_by_category: HashMap<String, u32>,
    /// Top 3 categories by success rate
    #[serde(default)]
    pub strengths: Vec<String>,
    /// Bottom 3 categories by success rate
    #[serde(default)]
    pub weaknesses: Vec<String>,
    /// Overall success rate across all categories (0.0-1.0)
    #[serde(default)]
    pub overall_success_rate: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<DateTime<Utc>>,
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_profile_default() {
        let profile = AgentProfile::default();
        assert!(profile.success_rate_by_category.is_empty());
        assert!(profile.strengths.is_empty());
        assert_eq!(profile.overall_success_rate, 0.0);
    }

    #[test]
    fn agent_profile_serde_roundtrip() {
        let mut profile = AgentProfile {
            agent_id: "agent-1".into(),
            department_id: "dept-1".into(),
            project_id: "proj-1".into(),
            overall_success_rate: 0.85,
            strengths: vec!["backend".into(), "api".into()],
            weaknesses: vec!["frontend".into()],
            updated_at: Some(Utc::now()),
            ..Default::default()
        };
        profile
            .success_rate_by_category
            .insert("backend".into(), 0.95);
        profile
            .success_rate_by_category
            .insert("frontend".into(), 0.60);
        profile
            .avg_duration_by_category
            .insert("backend".into(), 120);
        profile.total_tasks_by_category.insert("backend".into(), 10);

        let json = serde_json::to_string(&profile).unwrap();
        let parsed: AgentProfile = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.agent_id, "agent-1");
        assert_eq!(parsed.overall_success_rate, 0.85);
        assert_eq!(parsed.strengths.len(), 2);
        assert_eq!(
            *parsed.success_rate_by_category.get("backend").unwrap(),
            0.95
        );
    }

    #[test]
    fn agent_profile_backward_compat() {
        let json = r#"{"agent_id":"a","department_id":"d","project_id":"p"}"#;
        let parsed: AgentProfile = serde_json::from_str(json).unwrap();
        assert_eq!(parsed.agent_id, "a");
        assert!(parsed.success_rate_by_category.is_empty());
        assert_eq!(parsed.overall_success_rate, 0.0);
    }
}
