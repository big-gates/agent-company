use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::path::Path;
use tokio::io::AsyncWriteExt;

// ---------------------------------------------------------------------------
// Task timeline event recorder
// ---------------------------------------------------------------------------

/// The type of timeline event.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimelineEventType {
    TaskCreated,
    TaskQueued,
    TaskBlocked,
    TaskUnblocked,
    TaskStarted,
    QuestionAsked,
    QuestionAnswered,
    QuestionAutoResolved,
    TaskCompleted,
    TaskFailed,
    TaskCancelled,
    RetryStarted,
}

/// A single timeline event for a task.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TimelineEvent {
    pub event_type: TimelineEventType,
    pub timestamp: DateTime<Utc>,
    pub detail: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<serde_json::Value>,
}

/// Append a timeline event to the JSONL log for a specific task.
pub async fn record_event(
    base_dir: &Path,
    project_id: &str,
    dept_id: &str,
    task_id: &str,
    event: &TimelineEvent,
) -> Result<()> {
    let path = base_dir
        .join("projects")
        .join(project_id)
        .join("departments")
        .join(dept_id)
        .join("tasks")
        .join(task_id)
        .join("timeline.jsonl");

    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .context("Failed to create timeline directory")?;
    }

    let line = serde_json::to_string(event).context("Failed to serialize TimelineEvent")? + "\n";
    let mut file = tokio::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .await
        .context("Failed to open timeline log")?;
    file.write_all(line.as_bytes())
        .await
        .context("Failed to write timeline event")?;
    Ok(())
}

/// Read the most recent N timeline events for a specific task.
pub async fn read_timeline(
    base_dir: &Path,
    project_id: &str,
    dept_id: &str,
    task_id: &str,
    limit: usize,
) -> Result<Vec<TimelineEvent>> {
    let path = base_dir
        .join("projects")
        .join(project_id)
        .join("departments")
        .join(dept_id)
        .join("tasks")
        .join(task_id)
        .join("timeline.jsonl");

    if !path.exists() {
        return Ok(vec![]);
    }

    let content = tokio::fs::read_to_string(&path)
        .await
        .context("Failed to read timeline file")?;
    let events: Vec<TimelineEvent> = content
        .lines()
        .filter(|line| !line.trim().is_empty())
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect();

    // Return last N events
    let start = events.len().saturating_sub(limit);
    Ok(events[start..].to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn record_and_read_timeline() {
        let tmp = tempfile::tempdir().unwrap();
        let event = TimelineEvent {
            event_type: TimelineEventType::TaskCreated,
            timestamp: Utc::now(),
            detail: "Task created via chat".into(),
            metadata: None,
        };
        record_event(tmp.path(), "proj-1", "dept-1", "task-1", &event)
            .await
            .unwrap();

        let event2 = TimelineEvent {
            event_type: TimelineEventType::TaskQueued,
            timestamp: Utc::now(),
            detail: "Enqueued with priority normal".into(),
            metadata: Some(serde_json::json!({"priority": "normal"})),
        };
        record_event(tmp.path(), "proj-1", "dept-1", "task-1", &event2)
            .await
            .unwrap();

        let events = read_timeline(tmp.path(), "proj-1", "dept-1", "task-1", 10)
            .await
            .unwrap();
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].event_type, TimelineEventType::TaskCreated);
        assert_eq!(events[1].event_type, TimelineEventType::TaskQueued);
    }

    #[tokio::test]
    async fn read_timeline_empty() {
        let tmp = tempfile::tempdir().unwrap();
        let events = read_timeline(tmp.path(), "proj-1", "dept-1", "task-x", 10)
            .await
            .unwrap();
        assert!(events.is_empty());
    }

    #[tokio::test]
    async fn read_timeline_with_limit() {
        let tmp = tempfile::tempdir().unwrap();
        for i in 0..5 {
            let event = TimelineEvent {
                event_type: TimelineEventType::TaskStarted,
                timestamp: Utc::now(),
                detail: format!("Event {i}"),
                metadata: None,
            };
            record_event(tmp.path(), "p", "d", "t", &event)
                .await
                .unwrap();
        }
        let events = read_timeline(tmp.path(), "p", "d", "t", 3).await.unwrap();
        assert_eq!(events.len(), 3);
        assert_eq!(events[0].detail, "Event 2");
    }

    #[test]
    fn timeline_event_type_serde() {
        let evt_type = TimelineEventType::TaskBlocked;
        let json = serde_json::to_string(&evt_type).unwrap();
        assert_eq!(json, "\"task_blocked\"");

        let parsed: TimelineEventType = serde_json::from_str("\"question_auto_resolved\"").unwrap();
        assert_eq!(parsed, TimelineEventType::QuestionAutoResolved);
    }
}
