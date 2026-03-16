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
}

// ---------------------------------------------------------------------------
// TaskStatus
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Queued,
    Running,
    Completed,
    Failed,
    Cancelled,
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
    }

    #[test]
    fn task_result_serde() {
        let result = TaskResult {
            summary: "Implemented feature X".into(),
            files_changed: vec!["src/main.rs".into(), "src/lib.rs".into()],
            stdout_excerpt: Some("All tests passed".into()),
            duration_sec: 120,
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
        };
        let json = serde_json::to_string(&task).unwrap();
        let parsed: Task = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.id, task.id);
        assert_eq!(parsed.status, TaskStatus::Queued);
        assert_eq!(parsed.priority, TaskPriority::Normal);
        assert!(parsed.result.is_none());
        assert!(parsed.started_at.is_none());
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
            }),
            created_at: Utc::now(),
            started_at: Some(Utc::now()),
            completed_at: Some(Utc::now()),
        };
        let json = serde_json::to_string(&task).unwrap();
        let parsed: Task = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.status, TaskStatus::Completed);
        assert_eq!(parsed.priority, TaskPriority::High);
        assert!(parsed.result.is_some());
        let result = parsed.result.as_ref().unwrap();
        assert_eq!(result.duration_sec, 45);
    }
}
