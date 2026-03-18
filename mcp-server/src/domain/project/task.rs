use std::collections::HashSet;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------------------
// TaskPriority
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskPriority {
    Low,
    #[default]
    Normal,
    High,
    Critical,
}

// ---------------------------------------------------------------------------
// Task (new multi-project task model)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Task {
    pub id: String,
    pub project_id: String,
    pub department_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proposal_id: Option<String>,
    pub assigned_agent_id: String,
    pub title: String,
    pub description: String,
    pub status: TaskStatus,
    #[serde(default)]
    pub priority: TaskPriority,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<TaskResult>,
    pub created_at: DateTime<Utc>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub started_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed_at: Option<DateTime<Utc>>,
    /// Number of times this task has been retried.
    #[serde(default)]
    pub retry_count: u32,
    /// Maximum number of automatic retries (0 = no auto-retry).
    #[serde(default)]
    pub max_retries: u32,
    /// Context from previous failure — injected into prompt on retry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry_context: Option<RetryContext>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub interactions: Vec<InteractionRecord>,
    #[serde(default)]
    pub continuation_count: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    /// Task IDs that must complete before this task can start.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub depends_on: Vec<String>,
    /// Reason this task is blocked (set when status = Blocked).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocked_reason: Option<String>,
}

// ---------------------------------------------------------------------------
// TaskStatus
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Queued,
    Running,
    WaitingForInput,
    Blocked,
    Completed,
    Failed,
    Cancelled,
}

// ---------------------------------------------------------------------------
// RetryContext
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RetryContext {
    pub previous_error: String,
    pub previous_files_changed: Vec<String>,
    /// Current attempt number (1-indexed).
    pub attempt: u32,
    /// Total allowed attempts (1 + max_retries).
    pub max_attempts: u32,
    /// Learning-based retry strategy hints.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry_strategy: Option<RetryStrategy>,
}

/// Strategy hints from the learning engine to improve retry success.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RetryStrategy {
    pub approach_hint: String,
    pub suggest_model_change: bool,
    pub relevant_insights: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct InteractionRecord {
    pub question: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    pub response: Option<String>,
    pub agent_output_before_question: String,
    pub asked_at: DateTime<Utc>,
    pub responded_at: Option<DateTime<Utc>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_resolved: Option<bool>,
}

impl Task {
    pub const MAX_INTERACTIONS: u32 = 5;

    pub fn current_question(&self) -> Option<&InteractionRecord> {
        self.interactions.last().filter(|i| i.response.is_none())
    }

    pub fn can_ask_question(&self) -> bool {
        self.continuation_count < Self::MAX_INTERACTIONS
    }

    /// Whether this task can be automatically retried.
    pub fn can_auto_retry(&self) -> bool {
        self.max_retries > 0 && self.retry_count < self.max_retries
    }

    /// Exponential backoff delay for the next retry: 10s, 20s, 40s, ..., max 300s.
    pub fn next_retry_delay(&self) -> std::time::Duration {
        let secs = std::cmp::min(2u64.pow(self.retry_count) * 10, 300);
        std::time::Duration::from_secs(secs)
    }

    /// Whether this task has any declared dependencies.
    pub fn has_dependencies(&self) -> bool {
        !self.depends_on.is_empty()
    }

    /// Whether all dependencies have been completed.
    pub fn dependencies_satisfied(&self, completed_ids: &HashSet<String>) -> bool {
        self.depends_on.iter().all(|dep| completed_ids.contains(dep))
    }
}

// ---------------------------------------------------------------------------
// TaskResult
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TaskResult {
    pub summary: String,
    #[serde(default)]
    pub files_changed: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stdout_excerpt: Option<String>,
    pub duration_sec: u64,
    /// Trajectory events captured during execution
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub trajectory: Vec<crate::domain::project::episode::TrajectoryEvent>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_status_serde() {
        let status = TaskStatus::Running;
        let json = serde_json::to_string(&status).unwrap();
        assert_eq!(json, r#""running""#);

        let parsed: TaskStatus = serde_json::from_str(r#""queued""#).unwrap();
        assert_eq!(parsed, TaskStatus::Queued);

        let parsed: TaskStatus = serde_json::from_str(r#""cancelled""#).unwrap();
        assert_eq!(parsed, TaskStatus::Cancelled);

        let blocked: TaskStatus = serde_json::from_str(r#""blocked""#).unwrap();
        assert_eq!(blocked, TaskStatus::Blocked);
        let json = serde_json::to_string(&TaskStatus::Blocked).unwrap();
        assert_eq!(json, r#""blocked""#);
    }

    #[test]
    fn task_result_serde() {
        let result = TaskResult {
            summary: "Implemented feature X".into(),
            files_changed: vec!["src/main.rs".into(), "src/lib.rs".into()],
            stdout_excerpt: Some("All tests passed".into()),
            duration_sec: 120,
            trajectory: vec![],
        };
        let json = serde_json::to_string(&result).unwrap();
        let parsed: TaskResult = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.summary, result.summary);
        assert_eq!(parsed.files_changed.len(), 2);
        assert_eq!(parsed.duration_sec, 120);
    }

    #[test]
    fn task_priority_serde() {
        let p = TaskPriority::Critical;
        let json = serde_json::to_string(&p).unwrap();
        assert_eq!(json, r#""critical""#);

        let parsed: TaskPriority = serde_json::from_str(r#""high""#).unwrap();
        assert_eq!(parsed, TaskPriority::High);

        assert_eq!(TaskPriority::default(), TaskPriority::Normal);
    }

    #[test]
    fn task_priority_ordering() {
        assert!(TaskPriority::Low < TaskPriority::Normal);
        assert!(TaskPriority::Normal < TaskPriority::High);
        assert!(TaskPriority::High < TaskPriority::Critical);
    }

    #[test]
    fn task_serde_roundtrip() {
        let task = Task {
            id: "task-001".into(),
            project_id: "proj-001".into(),
            department_id: "dept-backend".into(),
            proposal_id: Some("prop-001".into()),
            assigned_agent_id: "agent-001".into(),
            title: "Implement endpoint".into(),
            description: "Add GET /api/users endpoint".into(),
            status: TaskStatus::Queued,
            priority: TaskPriority::Normal,
            result: None,
            created_at: Utc::now(),
            started_at: None,
            completed_at: None,
            retry_count: 0,
            max_retries: 0,
            retry_context: None,
            interactions: vec![],
            continuation_count: 0,
            tags: vec![],
            category: None,
            depends_on: vec![],
            blocked_reason: None,
        };
        let json = serde_json::to_string(&task).unwrap();
        let parsed: Task = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.id, task.id);
        assert_eq!(parsed.status, TaskStatus::Queued);
        assert_eq!(parsed.priority, TaskPriority::Normal);
        assert!(parsed.result.is_none());
        assert!(parsed.started_at.is_none());
        assert_eq!(parsed.retry_count, 0);
        assert_eq!(parsed.max_retries, 0);
        assert!(parsed.retry_context.is_none());
        assert!(parsed.tags.is_empty());
        assert!(parsed.category.is_none());
        assert!(parsed.depends_on.is_empty());
        assert!(parsed.blocked_reason.is_none());
    }

    #[test]
    fn task_priority_defaults_when_missing() {
        // Backward compat: old JSON without priority field
        let json = r#"{"id":"t","project_id":"p","department_id":"d","assigned_agent_id":"a","title":"T","description":"D","status":"queued","created_at":"2026-01-01T00:00:00Z"}"#;
        let parsed: Task = serde_json::from_str(json).unwrap();
        assert_eq!(parsed.priority, TaskPriority::Normal);
    }

    #[test]
    fn task_with_result() {
        let task = Task {
            id: "task-002".into(),
            project_id: "proj-001".into(),
            department_id: "dept-backend".into(),
            proposal_id: None,
            assigned_agent_id: "agent-001".into(),
            title: "Fix bug".into(),
            description: "Fix null pointer in handler".into(),
            status: TaskStatus::Completed,
            priority: TaskPriority::High,
            result: Some(TaskResult {
                summary: "Fixed null check".into(),
                files_changed: vec!["src/handler.rs".into()],
                stdout_excerpt: None,
                duration_sec: 45,
                trajectory: vec![],
            }),
            created_at: Utc::now(),
            started_at: Some(Utc::now()),
            completed_at: Some(Utc::now()),
            retry_count: 0,
            max_retries: 0,
            retry_context: None,
            interactions: vec![],
            continuation_count: 0,
            tags: vec![],
            category: None,
            depends_on: vec![],
            blocked_reason: None,
        };
        let json = serde_json::to_string(&task).unwrap();
        let parsed: Task = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.status, TaskStatus::Completed);
        assert_eq!(parsed.priority, TaskPriority::High);
        assert!(parsed.result.is_some());
        let result = parsed.result.as_ref().unwrap();
        assert_eq!(result.duration_sec, 45);
    }

    #[test]
    fn task_auto_retry_logic() {
        let mut task = Task {
            id: "t".into(),
            project_id: "p".into(),
            department_id: "d".into(),
            proposal_id: None,
            assigned_agent_id: "a".into(),
            title: "T".into(),
            description: "D".into(),
            status: TaskStatus::Failed,
            priority: TaskPriority::Normal,
            result: None,
            created_at: Utc::now(),
            started_at: None,
            completed_at: None,
            retry_count: 0,
            max_retries: 3,
            retry_context: None,
            interactions: vec![],
            continuation_count: 0,
            tags: vec![],
            category: None,
            depends_on: vec![],
            blocked_reason: None,
        };
        assert!(task.can_auto_retry());
        assert_eq!(task.next_retry_delay().as_secs(), 10);

        task.retry_count = 1;
        assert!(task.can_auto_retry());
        assert_eq!(task.next_retry_delay().as_secs(), 20);

        task.retry_count = 2;
        assert!(task.can_auto_retry());
        assert_eq!(task.next_retry_delay().as_secs(), 40);

        task.retry_count = 3;
        assert!(!task.can_auto_retry());
    }

    #[test]
    fn task_retry_delay_caps_at_300() {
        let task = Task {
            id: "t".into(),
            project_id: "p".into(),
            department_id: "d".into(),
            proposal_id: None,
            assigned_agent_id: "a".into(),
            title: "T".into(),
            description: "D".into(),
            status: TaskStatus::Failed,
            priority: TaskPriority::Normal,
            result: None,
            created_at: Utc::now(),
            started_at: None,
            completed_at: None,
            retry_count: 10,
            max_retries: 20,
            retry_context: None,
            interactions: vec![],
            continuation_count: 0,
            tags: vec![],
            category: None,
            depends_on: vec![],
            blocked_reason: None,
        };
        assert!(task.next_retry_delay().as_secs() <= 300);
    }

    #[test]
    fn task_status_waiting_for_input_serde() {
        let status = TaskStatus::WaitingForInput;
        let json = serde_json::to_string(&status).unwrap();
        assert_eq!(json, r#""waiting_for_input""#);
        let parsed: TaskStatus = serde_json::from_str(r#""waiting_for_input""#).unwrap();
        assert_eq!(parsed, TaskStatus::WaitingForInput);
    }

    #[test]
    fn task_interaction_helpers() {
        let mut task = Task {
            id: "t".into(),
            project_id: "p".into(),
            department_id: "d".into(),
            proposal_id: None,
            assigned_agent_id: "a".into(),
            title: "T".into(),
            description: "D".into(),
            status: TaskStatus::WaitingForInput,
            priority: TaskPriority::Normal,
            result: None,
            created_at: Utc::now(),
            started_at: None,
            completed_at: None,
            retry_count: 0,
            max_retries: 0,
            retry_context: None,
            interactions: vec![InteractionRecord {
                question: "Which DB?".into(),
                options: vec!["PostgreSQL".into(), "MySQL".into()],
                response: None,
                agent_output_before_question: "partial work".into(),
                asked_at: Utc::now(),
                responded_at: None,
                auto_resolved: None,
            }],
            continuation_count: 0,
            tags: vec![],
            category: None,
            depends_on: vec![],
            blocked_reason: None,
        };
        assert!(task.current_question().is_some());
        assert_eq!(task.current_question().unwrap().question, "Which DB?");
        assert!(task.can_ask_question());

        task.continuation_count = Task::MAX_INTERACTIONS;
        assert!(!task.can_ask_question());

        task.interactions[0].response = Some("PostgreSQL".into());
        assert!(task.current_question().is_none());
    }

    #[test]
    fn task_backward_compat_no_interactions() {
        let json = r#"{"id":"t","project_id":"p","department_id":"d","assigned_agent_id":"a","title":"T","description":"D","status":"queued","created_at":"2026-01-01T00:00:00Z"}"#;
        let parsed: Task = serde_json::from_str(json).unwrap();
        assert!(parsed.interactions.is_empty());
        assert_eq!(parsed.continuation_count, 0);
        assert!(parsed.depends_on.is_empty());
        assert!(parsed.blocked_reason.is_none());
    }

    #[test]
    fn dependencies_satisfied_empty() {
        let task = Task {
            id: "t1".into(),
            project_id: "p".into(),
            department_id: "d".into(),
            proposal_id: None,
            assigned_agent_id: "a".into(),
            title: "T".into(),
            description: "D".into(),
            status: TaskStatus::Queued,
            priority: TaskPriority::Normal,
            result: None,
            created_at: Utc::now(),
            started_at: None,
            completed_at: None,
            retry_count: 0,
            max_retries: 0,
            retry_context: None,
            interactions: vec![],
            continuation_count: 0,
            tags: vec![],
            category: None,
            depends_on: vec![],
            blocked_reason: None,
        };
        assert!(!task.has_dependencies());
        assert!(task.dependencies_satisfied(&HashSet::new()));
    }

    #[test]
    fn dependencies_satisfied_check() {
        let task = Task {
            id: "t2".into(),
            project_id: "p".into(),
            department_id: "d".into(),
            proposal_id: None,
            assigned_agent_id: "a".into(),
            title: "T".into(),
            description: "D".into(),
            status: TaskStatus::Blocked,
            priority: TaskPriority::Normal,
            result: None,
            created_at: Utc::now(),
            started_at: None,
            completed_at: None,
            retry_count: 0,
            max_retries: 0,
            retry_context: None,
            interactions: vec![],
            continuation_count: 0,
            tags: vec![],
            category: None,
            depends_on: vec!["dep-a".into(), "dep-b".into()],
            blocked_reason: Some("Waiting for dep-a, dep-b".into()),
        };
        assert!(task.has_dependencies());

        let mut completed = HashSet::new();
        assert!(!task.dependencies_satisfied(&completed));

        completed.insert("dep-a".into());
        assert!(!task.dependencies_satisfied(&completed));

        completed.insert("dep-b".into());
        assert!(task.dependencies_satisfied(&completed));
    }
}
