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
    /// Full execution trace: sequence of agent actions
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trajectory: Vec<TrajectoryEvent>,
    /// Whether the user accepted the patch/result
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub patch_accepted: Option<bool>,
    /// Reason for rejecting the patch (when patch_accepted = false)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feedback_reason: Option<String>,
    /// Auto-reviewer's decision if applicable
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reviewer_decision: Option<ReviewerDecision>,
    /// Task category for profiling and routing feedback
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_category: Option<String>,
}

// ---------------------------------------------------------------------------
// TrajectoryEvent
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TrajectoryEvent {
    pub event_type: TrajectoryEventType,
    pub detail: String,
    pub timestamp: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrajectoryEventType {
    FileRead,
    FileWrite,
    CommandExecute,
    Thinking,
    Question,
    Response,
}

// ---------------------------------------------------------------------------
// ReviewerDecision
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewerDecision {
    Approved,
    Rejected,
    NeedsRevision,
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
            trajectory: vec![],
            patch_accepted: None,
            feedback_reason: None,
            reviewer_decision: None,
            task_category: None,
        };
        let json = serde_json::to_string(&ep).unwrap();
        let parsed: Episode = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.id, "ep-1");
        assert!(parsed.outcome.is_success());
        // trajectory and reviewer_decision should be omitted from JSON
        assert!(!json.contains("trajectory"));
        assert!(!json.contains("reviewer_decision"));
        assert!(!json.contains("patch_accepted"));
        assert!(!json.contains("task_category"));
        assert!(!json.contains("feedback_reason"));
    }

    #[test]
    fn agent_memory_defaults() {
        let mem = AgentMemory::default();
        assert!(mem.conventions.is_empty());
        assert!(mem.familiar_files.is_empty());
        assert_eq!(mem.total_completed, 0);
    }

    #[test]
    fn trajectory_event_serde() {
        let evt = TrajectoryEvent {
            event_type: TrajectoryEventType::FileRead,
            detail: "Read src/main.rs".into(),
            timestamp: Utc::now(),
        };
        let json = serde_json::to_string(&evt).unwrap();
        assert!(json.contains("\"event_type\":\"file_read\""));
        let parsed: TrajectoryEvent = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.event_type, TrajectoryEventType::FileRead);
    }

    #[test]
    fn trajectory_event_type_variants() {
        let variants = [
            (TrajectoryEventType::FileRead, "\"file_read\""),
            (TrajectoryEventType::FileWrite, "\"file_write\""),
            (TrajectoryEventType::CommandExecute, "\"command_execute\""),
            (TrajectoryEventType::Thinking, "\"thinking\""),
            (TrajectoryEventType::Question, "\"question\""),
            (TrajectoryEventType::Response, "\"response\""),
        ];
        for (variant, expected) in &variants {
            let json = serde_json::to_string(variant).unwrap();
            assert_eq!(&json, expected);
        }
    }

    #[test]
    fn reviewer_decision_serde() {
        let decisions = [
            (ReviewerDecision::Approved, "\"approved\""),
            (ReviewerDecision::Rejected, "\"rejected\""),
            (ReviewerDecision::NeedsRevision, "\"needs_revision\""),
        ];
        for (decision, expected) in &decisions {
            let json = serde_json::to_string(decision).unwrap();
            assert_eq!(&json, expected);
            let parsed: ReviewerDecision = serde_json::from_str(&json).unwrap();
            assert_eq!(&parsed, decision);
        }
    }

    #[test]
    fn episode_backward_compat_without_new_fields() {
        // Simulate JSON from before the new fields were added
        let json = r#"{
            "id": "ep-old",
            "project_id": "p1",
            "department_id": "d1",
            "agent_id": "a1",
            "task_id": "t1",
            "task_title": "Old task",
            "outcome": {"status": "success", "summary": "Done"},
            "files_changed": [],
            "duration_sec": 60,
            "created_at": "2026-01-01T00:00:00Z",
            "insights": []
        }"#;
        let ep: Episode = serde_json::from_str(json).unwrap();
        assert!(ep.trajectory.is_empty());
        assert!(ep.patch_accepted.is_none());
        assert!(ep.feedback_reason.is_none());
        assert!(ep.reviewer_decision.is_none());
    }

    #[test]
    fn episode_with_trajectory_roundtrip() {
        let ep = Episode {
            id: "ep-2".into(),
            project_id: "proj-1".into(),
            department_id: "dept-1".into(),
            agent_id: "agent-1".into(),
            task_id: "task-1".into(),
            task_title: "Add feature".into(),
            outcome: EpisodeOutcome::Success {
                summary: "Feature added".into(),
            },
            files_changed: vec!["src/lib.rs".into()],
            duration_sec: 300,
            created_at: Utc::now(),
            insights: vec![],
            trajectory: vec![
                TrajectoryEvent {
                    event_type: TrajectoryEventType::FileRead,
                    detail: "Read src/lib.rs".into(),
                    timestamp: Utc::now(),
                },
                TrajectoryEvent {
                    event_type: TrajectoryEventType::FileWrite,
                    detail: "Wrote src/lib.rs".into(),
                    timestamp: Utc::now(),
                },
            ],
            patch_accepted: Some(true),
            feedback_reason: Some("Bad approach".into()),
            reviewer_decision: Some(ReviewerDecision::Approved),
            task_category: Some("backend".into()),
        };
        let json = serde_json::to_string(&ep).unwrap();
        assert!(json.contains("\"trajectory\""));
        assert!(json.contains("\"patch_accepted\":true"));
        assert!(json.contains("\"feedback_reason\":\"Bad approach\""));
        assert!(json.contains("\"reviewer_decision\":\"approved\""));
        let parsed: Episode = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.trajectory.len(), 2);
        assert_eq!(parsed.patch_accepted, Some(true));
        assert_eq!(parsed.feedback_reason, Some("Bad approach".into()));
        assert_eq!(parsed.reviewer_decision, Some(ReviewerDecision::Approved));
    }

    #[test]
    fn insight_type_serde() {
        let t = InsightType::FailurePattern;
        let json = serde_json::to_string(&t).unwrap();
        assert_eq!(json, "\"failure_pattern\"");
    }
}
