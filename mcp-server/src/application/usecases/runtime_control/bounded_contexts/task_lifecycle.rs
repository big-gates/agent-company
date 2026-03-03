use crate::domain::runtime::entities::{RuntimeEvent, WorkTask};

pub(in crate::application::usecases::runtime_control) fn retry_status_from_stage(
    stage: &str,
) -> &'static str {
    match stage.trim().to_uppercase().as_str() {
        "PLAN" => "planning",
        "WORK" => "working",
        "REVIEW" => "reviewing",
        "COMPOUND" => "compounding",
        _ => "pending",
    }
}

pub(in crate::application::usecases::runtime_control) fn infer_failed_stage_from_blocked_reason(
    reason: &str,
) -> Option<&'static str> {
    let normalized = reason.trim().to_uppercase();
    if normalized.is_empty() {
        return None;
    }

    if normalized.contains("PLAN 자동 실행 실패") {
        return Some("PLAN");
    }
    if normalized.contains("WORK 자동 실행 실패") {
        return Some("WORK");
    }
    if normalized.contains("REVIEW 자동 실행 실패") {
        return Some("REVIEW");
    }
    if normalized.contains("COMPOUND 자동 실행 실패") {
        return Some("COMPOUND");
    }

    None
}

pub(in crate::application::usecases::runtime_control) fn infer_failed_stage_from_blocked_event(
    event: &RuntimeEvent,
) -> Option<&'static str> {
    if !event.stage.trim().eq_ignore_ascii_case("BLOCKED") {
        return None;
    }
    infer_failed_stage_from_blocked_reason(event.message.as_str())
}

pub(in crate::application::usecases::runtime_control) fn normalize_resume_target_status(
    status: &str,
) -> Option<&'static str> {
    match status.trim().to_lowercase().as_str() {
        "pending" | "planning" | "draft" | "planned" => Some("planning"),
        "working" | "work" | "in-progress" => Some("working"),
        "reviewing" | "review" => Some("reviewing"),
        "compounding" | "compound" => Some("compounding"),
        _ => None,
    }
}

pub(in crate::application::usecases::runtime_control) fn infer_resume_status_from_pause_message(
    message: &str,
) -> Option<&'static str> {
    let marker = "resumeStatus=";
    let start = message.find(marker)?;
    let tail = &message[start + marker.len()..];
    let raw = tail
        .split(|ch: char| ch.is_whitespace() || matches!(ch, ',' | ')' | '(' | '"' | '\''))
        .next()
        .unwrap_or("");
    if raw.is_empty() {
        return None;
    }
    normalize_resume_target_status(raw)
}

pub(in crate::application::usecases::runtime_control) fn infer_resume_status_from_paused_event(
    event: &RuntimeEvent,
) -> Option<&'static str> {
    if !event.stage.trim().eq_ignore_ascii_case("PAUSED") {
        return None;
    }
    infer_resume_status_from_pause_message(event.message.as_str())
}

pub(in crate::application::usecases::runtime_control) fn task_state_bucket(
    status: &str,
) -> &'static str {
    match status.trim().to_lowercase().as_str() {
        "pending" | "planning" | "draft" | "planned" => "queue",
        "working" | "work" | "in-progress" | "reviewing" | "review" | "compounding" => {
            "in-progress"
        }
        "done" | "completed" | "compound" | "archived" => "done",
        "paused" => "paused",
        _ => "queue",
    }
}

pub(in crate::application::usecases::runtime_control) fn is_done_task_status(status: &str) -> bool {
    task_state_bucket(status) == "done"
}

pub(in crate::application::usecases::runtime_control) fn is_paused_task_status(
    status: &str,
) -> bool {
    status.trim().to_lowercase() == "paused"
}

pub(in crate::application::usecases::runtime_control) fn is_runnable_task_status(
    status: &str,
) -> bool {
    matches!(
        status.trim().to_lowercase().as_str(),
        "pending"
            | "planning"
            | "draft"
            | "planned"
            | "working"
            | "work"
            | "in-progress"
            | "reviewing"
            | "review"
            | "compounding"
            | "solo_executing"
    )
}

pub(in crate::application::usecases::runtime_control) fn is_runtime_stop_cancellation_reason(
    reason: &str,
) -> bool {
    let reason = reason.trim();
    !reason.is_empty()
        && (reason.contains("RUNTIME_STOP_REQUESTED(") || reason.contains("RUNTIME_STOP_ALL("))
}

pub(in crate::application::usecases::runtime_control) fn is_task_pause_cancellation_reason(
    reason: &str,
) -> bool {
    let reason = reason.trim();
    !reason.is_empty()
        && (reason.contains("TASK_PAUSE_REQUEST(") || reason.contains("TASK_PAUSE_ALL("))
}

pub(in crate::application::usecases::runtime_control) fn find_next_runnable_task_index(
    tasks: &[WorkTask],
    start_index: usize,
) -> Option<usize> {
    if tasks.is_empty() {
        return None;
    }

    if let Some((index, _)) = tasks
        .iter()
        .enumerate()
        .skip(start_index)
        .find(|(_, task)| is_runnable_task_status(&task.status))
    {
        return Some(index);
    }

    let loop_end = start_index.min(tasks.len());
    tasks
        .iter()
        .enumerate()
        .take(loop_end)
        .find(|(_, task)| is_runnable_task_status(&task.status))
        .map(|(index, _)| index)
}

#[cfg(test)]
mod tests {
    use super::{
        infer_failed_stage_from_blocked_reason, infer_resume_status_from_pause_message,
        is_runtime_stop_cancellation_reason, is_task_pause_cancellation_reason,
        normalize_resume_target_status, retry_status_from_stage,
    };

    #[test]
    fn retry_status_from_stage_maps_known_stages() {
        assert_eq!(retry_status_from_stage("PLAN"), "planning");
        assert_eq!(retry_status_from_stage("WORK"), "working");
        assert_eq!(retry_status_from_stage("REVIEW"), "reviewing");
        assert_eq!(retry_status_from_stage("COMPOUND"), "compounding");
        assert_eq!(retry_status_from_stage("unknown"), "pending");
    }

    #[test]
    fn infer_failed_stage_from_blocked_reason_extracts_stage_name() {
        assert_eq!(
            infer_failed_stage_from_blocked_reason("COMPOUND 자동 실행 실패: merge conflict"),
            Some("COMPOUND")
        );
        assert_eq!(
            infer_failed_stage_from_blocked_reason("승인 대기: PLAN -> WORK"),
            None
        );
    }

    #[test]
    fn normalize_resume_target_status_recognizes_aliases() {
        assert_eq!(normalize_resume_target_status("work"), Some("working"));
        assert_eq!(normalize_resume_target_status("planned"), Some("planning"));
        assert_eq!(normalize_resume_target_status("blocked"), None);
    }

    #[test]
    fn infer_resume_status_from_pause_message_reads_marker() {
        assert_eq!(
            infer_resume_status_from_pause_message("task 일시정지 요청 수신 resumeStatus=review"),
            Some("reviewing")
        );
        assert_eq!(
            infer_resume_status_from_pause_message("task 일시정지 요청 수신"),
            None
        );
    }

    #[test]
    fn cancellation_reason_flags_require_specific_markers() {
        assert!(is_runtime_stop_cancellation_reason(
            "RUNTIME_STOP_REQUESTED(workdir=/tmp)"
        ));
        assert!(!is_runtime_stop_cancellation_reason(
            "TASK_PAUSE_REQUEST(workId=1)"
        ));
        assert!(is_task_pause_cancellation_reason(
            "TASK_PAUSE_REQUEST(workId=work-1, requestId=req)"
        ));
        assert!(!is_task_pause_cancellation_reason(
            "RUNTIME_STOP_ALL(reason=test)"
        ));
    }
}
