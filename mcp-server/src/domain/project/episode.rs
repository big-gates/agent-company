//! Episode model for task-based learning.
//!
//! Each completed task produces an episode that records what happened,
//! what files were changed, how long it took, and whether it succeeded.
//! Over time, episodes are analyzed to extract patterns and improve
//! agent behavior.

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// Episode
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Episode {
    pub id: String,
    pub project_id: String,
    pub department_id: String,
    pub agent_id: String,
    pub task_id: String,
    pub task_title: String,
    pub outcome: EpisodeOutcome,
    pub files_changed: Vec<String>,
    pub duration_sec: u64,
    pub created_at: DateTime<Utc>,
    #[serde(default)]
    pub insights: Vec<String>,
}

// ---------------------------------------------------------------------------
// EpisodeOutcome
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum EpisodeOutcome {
    Success { summary: String },
    Failed { reason: String },
}

impl EpisodeOutcome {
    pub fn is_success(&self) -> bool {
        matches!(self, Self::Success { .. })
    }
}

// ---------------------------------------------------------------------------
// AgentMemory — per-agent learned context
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AgentMemory {
    pub agent_id: String,
    pub project_id: String,
    pub department_id: String,
    /// Learned coding conventions for this department.
    #[serde(default)]
    pub conventions: Vec<Convention>,
    /// File patterns this agent frequently modifies.
    #[serde(default)]
    pub familiar_files: Vec<String>,
    /// Task summaries from recent completions.
    #[serde(default)]
    pub task_summaries: Vec<TaskSummary>,
    /// Preferred approaches discovered through experience.
    #[serde(default)]
    pub preferred_approaches: Vec<String>,
    /// Total tasks completed.
    #[serde(default)]
    pub total_completed: u32,
    /// Total tasks failed.
    #[serde(default)]
    pub total_failed: u32,
    pub updated_at: Option<DateTime<Utc>>,
}

// ---------------------------------------------------------------------------
// Convention
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Convention {
    pub pattern: String,
    pub description: String,
    /// How many times this convention was observed.
    pub frequency: u32,
}

// ---------------------------------------------------------------------------
// TaskSummary
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TaskSummary {
    pub task_title: String,
    pub outcome: String,
    pub files_changed: Vec<String>,
    pub completed_at: DateTime<Utc>,
}

// ---------------------------------------------------------------------------
// LearningInsight — extracted pattern from episodes
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct LearningInsight {
    pub id: String,
    pub project_id: String,
    pub department_id: String,
    pub insight_type: InsightType,
    pub description: String,
    pub evidence_count: u32,
    pub created_at: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InsightType {
    FailurePattern,
    SuccessPattern,
    FileHotspot,
    DurationAnomaly,
    CrossDepartmentCorrelation,
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn episode_outcome_serde() {
        let success = EpisodeOutcome::Success {
            summary: "All tests pass".into(),
        };
        let json = serde_json::to_string(&success).unwrap();
        assert!(json.contains("\"status\":\"success\""));

        let failed = EpisodeOutcome::Failed {
            reason: "Build error".into(),
        };
        let json = serde_json::to_string(&failed).unwrap();
        assert!(json.contains("\"status\":\"failed\""));

        let parsed: EpisodeOutcome = serde_json::from_str(&json).unwrap();
        assert!(!parsed.is_success());
    }

    #[test]
    fn episode_roundtrip() {
        let ep = Episode {
            id: "ep-1".into(),
            project_id: "proj-1".into(),
            department_id: "dept-1".into(),
            agent_id: "agent-1".into(),
            task_id: "task-1".into(),
            task_title: "Fix bug".into(),
            outcome: EpisodeOutcome::Success {
                summary: "Fixed null check".into(),
            },
            files_changed: vec!["src/main.rs".into()],
            duration_sec: 120,
            created_at: Utc::now(),
            insights: vec![],
        };
        let json = serde_json::to_string(&ep).unwrap();
        let parsed: Episode = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.id, "ep-1");
        assert!(parsed.outcome.is_success());
    }

    #[test]
    fn agent_memory_defaults() {
        let mem = AgentMemory::default();
        assert!(mem.conventions.is_empty());
        assert!(mem.familiar_files.is_empty());
        assert_eq!(mem.total_completed, 0);
    }

    #[test]
    fn insight_type_serde() {
        let t = InsightType::FailurePattern;
        let json = serde_json::to_string(&t).unwrap();
        assert_eq!(json, "\"failure_pattern\"");
    }
}
