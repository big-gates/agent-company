use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SuggestionSource {
    AnomalyDetection,
    PerformanceAnalysis,
    LearningInsight,
    StaleTask,
    HealthCheck,
    PatrolScan,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SuggestionPriority {
    Critical,
    High,
    Medium,
    Low,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SuggestionStatus {
    Pending,
    Accepted,
    Dismissed,
    Expired,
    AutoExecuted,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SuggestedAction {
    CreateTask,
    ChangeRouting,
    RunPatrol,
    ReviewConfig,
    InvestigateAgent,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Suggestion {
    pub id: String,
    pub project_id: String,
    pub source: SuggestionSource,
    pub category: String,
    pub title: String,
    pub description: String,
    pub priority: SuggestionPriority,
    pub suggested_action: SuggestedAction,
    pub action_payload: serde_json::Value,
    pub status: SuggestionStatus,
    pub dedup_key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub department_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    pub created_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub executed_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub execution_result: Option<String>,
    #[serde(default)]
    pub auto_executed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidence: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dismiss_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SuggestionOutcome {
    pub suggestion_id: String,
    pub project_id: String,
    pub source: SuggestionSource,
    pub action: SuggestedAction,
    pub priority: SuggestionPriority,
    pub execution_result: String,
    pub auto_executed: bool,
    pub resolved_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub confidence: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before_snapshot: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SuggestionStats {
    pub total: u32,
    pub pending: u32,
    pub accepted: u32,
    pub dismissed: u32,
    pub auto_executed: u32,
    pub expired: u32,
    pub acceptance_rate: f64,
    pub auto_execution_rate: f64,
    pub by_source: HashMap<String, u32>,
    pub by_priority: HashMap<String, u32>,
    pub avg_confidence: f64,
    pub avg_improvement_pct: f64,
    pub impact_measured_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SuggestionImpact {
    pub suggestion_id: String,
    pub project_id: String,
    pub action: SuggestedAction,
    pub before_metrics: serde_json::Value,
    pub after_metrics: serde_json::Value,
    pub measured_at: DateTime<Utc>,
    pub improvement_pct: f64,
}

impl std::fmt::Display for SuggestionSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::AnomalyDetection => write!(f, "anomaly_detection"),
            Self::PerformanceAnalysis => write!(f, "performance_analysis"),
            Self::LearningInsight => write!(f, "learning_insight"),
            Self::StaleTask => write!(f, "stale_task"),
            Self::HealthCheck => write!(f, "health_check"),
            Self::PatrolScan => write!(f, "patrol_scan"),
        }
    }
}

impl std::fmt::Display for SuggestionPriority {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Critical => write!(f, "critical"),
            Self::High => write!(f, "high"),
            Self::Medium => write!(f, "medium"),
            Self::Low => write!(f, "low"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suggestion_serde_roundtrip() {
        let suggestion = Suggestion {
            id: "sug-1".into(),
            project_id: "proj-1".into(),
            source: SuggestionSource::AnomalyDetection,
            category: "failure_rate".into(),
            title: "High failure rate in backend".into(),
            description: "Backend department has 40% failure rate".into(),
            priority: SuggestionPriority::High,
            suggested_action: SuggestedAction::InvestigateAgent,
            action_payload: serde_json::json!({"department_id": "dept-1"}),
            status: SuggestionStatus::Pending,
            dedup_key: "anomaly_detection:failure_rate:dept-1".into(),
            department_id: Some("dept-1".into()),
            agent_id: None,
            created_at: Utc::now(),
            resolved_at: None,
            executed_at: None,
            execution_result: None,
            auto_executed: false,
            confidence: Some(0.75),
            dismiss_reason: None,
        };

        let json = serde_json::to_string(&suggestion).unwrap();
        let deserialized: Suggestion = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized.id, "sug-1");
        assert_eq!(deserialized.source, SuggestionSource::AnomalyDetection);
        assert_eq!(deserialized.priority, SuggestionPriority::High);
        assert_eq!(deserialized.status, SuggestionStatus::Pending);
    }

    #[test]
    fn status_serde() {
        let status = SuggestionStatus::Accepted;
        let json = serde_json::to_string(&status).unwrap();
        assert_eq!(json, r#""accepted""#);

        let parsed: SuggestionStatus = serde_json::from_str(r#""dismissed""#).unwrap();
        assert_eq!(parsed, SuggestionStatus::Dismissed);

        let auto: SuggestionStatus = serde_json::from_str(r#""auto_executed""#).unwrap();
        assert_eq!(auto, SuggestionStatus::AutoExecuted);
    }

    #[test]
    fn source_serde() {
        let source = SuggestionSource::LearningInsight;
        let json = serde_json::to_string(&source).unwrap();
        assert_eq!(json, r#""learning_insight""#);
    }
}
