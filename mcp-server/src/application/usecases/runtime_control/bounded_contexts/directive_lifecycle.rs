use std::collections::HashSet;

use crate::domain::runtime::entities::{RuntimeEvent, WorkTask};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::application::usecases::runtime_control) struct DirectiveStatusAggregate {
    pub status: String,
    pub terminal: bool,
    pub task_count: usize,
    pub completed_tasks: usize,
    pub blocked_tasks: usize,
    pub active_tasks: usize,
    pub work_ids: Vec<String>,
    pub last_stage: Option<String>,
    pub blocked_reason: Option<String>,
}

fn is_done_task_status(status: &str) -> bool {
    matches!(
        status.trim().to_lowercase().as_str(),
        "done" | "completed" | "compound" | "archived"
    )
}

pub(in crate::application::usecases::runtime_control) fn aggregate_directive_status(
    directive_id: &str,
    tasks: &[WorkTask],
    events: &[RuntimeEvent],
) -> Option<DirectiveStatusAggregate> {
    let directive_tasks = tasks
        .iter()
        .filter(|task| task.directive_id.as_deref() == Some(directive_id))
        .collect::<Vec<_>>();
    if directive_tasks.is_empty() {
        return None;
    }

    let task_count = directive_tasks.len();
    let completed_tasks = directive_tasks
        .iter()
        .filter(|task| is_done_task_status(&task.status))
        .count();
    let blocked_tasks = directive_tasks
        .iter()
        .filter(|task| task.status.trim().eq_ignore_ascii_case("blocked"))
        .count();
    let active_tasks = task_count.saturating_sub(completed_tasks + blocked_tasks);
    let terminal = blocked_tasks > 0 || completed_tasks == task_count;
    let status = if blocked_tasks > 0 {
        "blocked"
    } else if completed_tasks == task_count {
        "completed"
    } else if active_tasks > 0 {
        "running"
    } else {
        "pending"
    }
    .to_string();

    let work_ids = directive_tasks
        .iter()
        .map(|task| task.work_id.clone())
        .collect::<Vec<_>>();
    let work_id_set = work_ids
        .iter()
        .map(|id| id.as_str())
        .collect::<HashSet<_>>();
    let related_events = events
        .iter()
        .filter(|event| work_id_set.contains(event.work_id.as_str()))
        .collect::<Vec<_>>();
    let last_stage = related_events.last().map(|event| event.stage.clone());
    let blocked_reason = related_events
        .iter()
        .rev()
        .find(|event| event.stage.trim().eq_ignore_ascii_case("BLOCKED"))
        .map(|event| event.message.clone())
        .filter(|value| !value.trim().is_empty());

    Some(DirectiveStatusAggregate {
        status,
        terminal,
        task_count,
        completed_tasks,
        blocked_tasks,
        active_tasks,
        work_ids,
        last_stage,
        blocked_reason,
    })
}

#[cfg(test)]
mod tests {
    use super::aggregate_directive_status;
    use crate::domain::runtime::entities::{RuntimeEvent, WorkTask};

    fn sample_task(work_id: &str, directive_id: Option<&str>, status: &str) -> WorkTask {
        WorkTask {
            work_id: work_id.to_string(),
            title: "sample".to_string(),
            dod: vec![],
            goal: None,
            target_files: vec![],
            verification_commands: vec![],
            non_goals: vec![],
            work_execution_mode: None,
            assignee: "chief".to_string(),
            status: status.to_string(),
            directive_id: directive_id.map(str::to_string),
            risk_level: None,
            due_by: None,
            execution_mode: None,
        }
    }

    fn sample_event(work_id: &str, stage: &str, message: &str) -> RuntimeEvent {
        RuntimeEvent {
            timestamp: "2026-01-01T00:00:00Z".to_string(),
            level: "info".to_string(),
            stage: stage.to_string(),
            agent: "chief".to_string(),
            workdir: "/tmp/work".to_string(),
            work_id: work_id.to_string(),
            operating_mode: "adaptive".to_string(),
            risk_level: "low".to_string(),
            policy_hash: "hash".to_string(),
            title: None,
            message: message.to_string(),
            source: None,
        }
    }

    #[test]
    fn aggregate_directive_status_returns_none_when_no_task_matches() {
        let tasks = vec![sample_task("work-1", Some("directive-a"), "pending")];
        let result = aggregate_directive_status("directive-b", &tasks, &[]);
        assert!(result.is_none());
    }

    #[test]
    fn aggregate_directive_status_marks_completed_when_all_done() {
        let tasks = vec![
            sample_task("work-1", Some("directive-a"), "done"),
            sample_task("work-2", Some("directive-a"), "archived"),
        ];
        let events = vec![sample_event("work-2", "COMPOUND", "completed")];
        let result = aggregate_directive_status("directive-a", &tasks, &events)
            .expect("directive aggregate should exist");
        assert_eq!(result.status, "completed");
        assert!(result.terminal);
        assert_eq!(result.completed_tasks, 2);
        assert_eq!(result.blocked_tasks, 0);
        assert_eq!(result.active_tasks, 0);
        assert_eq!(result.last_stage.as_deref(), Some("COMPOUND"));
    }

    #[test]
    fn aggregate_directive_status_prioritizes_blocked_and_infers_reason() {
        let tasks = vec![
            sample_task("work-1", Some("directive-a"), "blocked"),
            sample_task("work-2", Some("directive-a"), "working"),
        ];
        let events = vec![
            sample_event("work-2", "WORK", "running"),
            sample_event("work-1", "BLOCKED", "failureKind=ScopeViolation"),
        ];
        let result = aggregate_directive_status("directive-a", &tasks, &events)
            .expect("directive aggregate should exist");
        assert_eq!(result.status, "blocked");
        assert!(result.terminal);
        assert_eq!(result.blocked_tasks, 1);
        assert_eq!(
            result.blocked_reason.as_deref(),
            Some("failureKind=ScopeViolation")
        );
    }
}
