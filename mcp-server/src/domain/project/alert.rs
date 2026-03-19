use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AlertSeverity {
    Info,
    Warning,
    Critical,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AlertType {
    FailureRateSpike,
    DurationAnomaly,
    BudgetBurnRate,
    AgentDegradation,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectAlert {
    pub id: String,
    pub project_id: String,
    pub alert_type: AlertType,
    pub severity: AlertSeverity,
    pub title: String,
    pub description: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub department_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_id: Option<String>,
    pub created_at: DateTime<Utc>,
    #[serde(default)]
    pub acknowledged: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acknowledged_at: Option<DateTime<Utc>>,
}

impl std::fmt::Display for AlertSeverity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Info => write!(f, "info"),
            Self::Warning => write!(f, "warning"),
            Self::Critical => write!(f, "critical"),
        }
    }
}

impl std::fmt::Display for AlertType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::FailureRateSpike => write!(f, "failure_rate_spike"),
            Self::DurationAnomaly => write!(f, "duration_anomaly"),
            Self::BudgetBurnRate => write!(f, "budget_burn_rate"),
            Self::AgentDegradation => write!(f, "agent_degradation"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alert_serde_roundtrip() {
        let alert = ProjectAlert {
            id: "alert-1".into(),
            project_id: "proj-1".into(),
            alert_type: AlertType::FailureRateSpike,
            severity: AlertSeverity::Warning,
            title: "High failure rate in backend".into(),
            description: "Failure rate exceeded threshold".into(),
            department_id: Some("dept-1".into()),
            agent_id: None,
            created_at: Utc::now(),
            acknowledged: false,
            acknowledged_at: None,
        };

        let json = serde_json::to_string(&alert).unwrap();
        let deserialized: ProjectAlert = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized.id, "alert-1");
        assert_eq!(deserialized.alert_type, AlertType::FailureRateSpike);
        assert_eq!(deserialized.severity, AlertSeverity::Warning);
        assert!(!deserialized.acknowledged);
    }
}
