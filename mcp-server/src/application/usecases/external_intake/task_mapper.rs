//! Maps normalized webhook events to task creation parameters.

use super::webhook_handler::NormalizedEvent;

pub struct TaskCreationParams {
    pub title: String,
    pub description: String,
    pub priority: String,
    pub category: Option<String>,
    pub tags: Vec<String>,
}

/// Map a normalized event into task creation parameters.
pub fn map_event_to_task(event: &NormalizedEvent) -> Option<TaskCreationParams> {
    match event.event_type.as_str() {
        "issue_opened" => Some(TaskCreationParams {
            title: event.title.clone(),
            description: event.description.clone(),
            priority: event.priority.clone(),
            category: event.suggested_category.clone(),
            tags: vec!["webhook".into(), "github".into(), "issue".into()],
        }),
        "ci_failed" => Some(TaskCreationParams {
            title: event.title.clone(),
            description: event.description.clone(),
            priority: event.priority.clone(),
            category: Some("bug".into()),
            tags: vec!["webhook".into(), "ci".into(), "failure".into()],
        }),
        "review_requested" => Some(TaskCreationParams {
            title: event.title.clone(),
            description: event.description.clone(),
            priority: event.priority.clone(),
            category: Some("review".into()),
            tags: vec!["webhook".into(), "review".into()],
        }),
        // CI passed — no task needed
        "ci_passed" => None,
        _ => Some(TaskCreationParams {
            title: event.title.clone(),
            description: event.description.clone(),
            priority: event.priority.clone(),
            category: event.suggested_category.clone(),
            tags: vec!["webhook".into(), event.source.clone()],
        }),
    }
}
