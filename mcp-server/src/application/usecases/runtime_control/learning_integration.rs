use std::{
    collections::HashMap,
    env,
    path::{Path, PathBuf},
    sync::Arc,
};

use chrono::Utc;
use serde_json::json;
use tokio::sync::{RwLock, broadcast};

use super::{
    AutoFollowUpRegistrationResult, DirectiveRecord, ExperienceReflectionSpawnArgs,
    FollowUpDirectiveEnsureStatus, LogBuffers, WsPushEvent,
    DIRECTIVE_STATUS_ROUTED, DIRECTIVE_STATUS_SUBMITTED,
    append_auto_approval_events,
    build_compound_follow_up_suggestion,
    build_directive_based_dod,
    build_effective_reports_to_map,
    build_task_title_from_instruction,
    discover_learning_engine_root,
    enforce_feature_development_structured_fields,
    experience_store,
    find_next_runnable_task_index,
    find_repeated_follow_up_directive_id,
    follow_up_directive_marker,
    format_exit_status_detail,
    is_done_task_status,
    is_follow_up_instruction,
    is_runtime_control_split_backlog_follow_up_instruction,
    normalize_agent_field,
    normalize_operating_mode,
    normalize_priority,
    normalize_risk_level,
    normalize_runtime_user_settings,
    normalize_task_risk,
    parse_directive_structured_fields,
    parse_follow_up_repeat_confirmation,
    prepare_directive_instruction_from_fields,
    push_log_message,
    push_stderr,
    push_stdout,
    read_policy_hash_for_paths,
    reflection_engine,
    reporting,
    resolve_directive_target_chiefs,
    resolve_group_root_id,
    resolve_uv_binary_runtime,
    summarize_paths,
    task_requires_runtime_control_split_backlog_gate,
    truncate_with_ellipsis,
    validate_required_structured_fields,
    work_id_timestamp_suffix,
};
use super::cycle_reporting::{
    HistoryReindexDispatchArgs, dispatch_history_reindex,
};
use super::policy::RISK_LEVEL_HIGH;
use crate::application::{
    errors::ApplicationError,
    ports::outbound::{RuntimePaths, RuntimeRepository, RuntimeUserAgent},
};
use crate::domain::runtime::WorkTask;

// ─── Metrics ───────────────────────────────────────────────────────────────

pub(super) async fn append_metrics_event(
    paths: &RuntimePaths,
    event: serde_json::Value,
    max_entries: usize,
) -> Result<(), ApplicationError> {
    reporting::append_metrics_event(paths, event, max_entries).await
}

// ─── Directives IO ─────────────────────────────────────────────────────────

pub(super) fn directives_path(paths: &RuntimePaths) -> PathBuf {
    paths.company_dir.join("tasks").join("directives.json")
}

pub(super) async fn read_directive_records_for_paths(
    paths: &RuntimePaths,
) -> Result<Vec<DirectiveRecord>, ApplicationError> {
    let path = directives_path(paths);
    if !path.exists() {
        return Ok(vec![]);
    }

    let raw = tokio::fs::read_to_string(path).await?;
    let parsed = serde_json::from_str::<Vec<DirectiveRecord>>(&raw).unwrap_or_default();
    Ok(parsed)
}

pub(super) async fn write_directive_records_for_paths(
    paths: &RuntimePaths,
    directives: &[DirectiveRecord],
) -> Result<(), ApplicationError> {
    let path = directives_path(paths);
    if let Some(parent) = path.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let encoded = serde_json::to_string_pretty(directives)?;
    tokio::fs::write(path, format!("{encoded}\n")).await?;
    Ok(())
}

pub(super) async fn write_tasks_with_merge(
    repository: &Arc<dyn RuntimeRepository>,
    paths: &RuntimePaths,
    updates: &[WorkTask],
) -> Result<(), ApplicationError> {
    let current = repository.read_tasks(paths).await?;
    if current.is_empty() {
        repository.write_tasks(paths, updates).await?;
        return Ok(());
    }

    let mut update_by_work_id: HashMap<String, WorkTask> = updates
        .iter()
        .map(|task| (task.work_id.clone(), task.clone()))
        .collect();
    let mut merged = Vec::<WorkTask>::with_capacity(current.len().max(updates.len()));

    for task in current {
        if let Some(updated) = update_by_work_id.remove(&task.work_id) {
            merged.push(updated);
        } else {
            merged.push(task);
        }
    }

    for task in updates {
        if let Some(updated) = update_by_work_id.remove(&task.work_id) {
            merged.push(updated);
        }
    }

    repository.write_tasks(paths, &merged).await?;
    Ok(())
}

// ─── Directive follow-up helpers ───────────────────────────────────────────

pub(super) fn next_follow_up_work_id(tasks: &[WorkTask], source_work_id: &str) -> String {
    let base = format!(
        "{}-follow-up-{}",
        source_work_id,
        work_id_timestamp_suffix()
    );
    if !tasks.iter().any(|task| task.work_id == base) {
        return base;
    }

    let mut index = 2usize;
    loop {
        let candidate = format!("{}-{}", base, index);
        if !tasks.iter().any(|task| task.work_id == candidate) {
            return candidate;
        }
        index += 1;
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn register_auto_compound_follow_up_directive(
    repository: &Arc<dyn RuntimeRepository>,
    paths: &RuntimePaths,
    workdir: &str,
    source_task: &WorkTask,
    operating_mode: &str,
    policy_hash: &str,
    follow_up_draft: &str,
    metrics_max_entries: usize,
) -> Result<Option<AutoFollowUpRegistrationResult>, ApplicationError> {
    let mut directives = read_directive_records_for_paths(paths).await?;
    if has_follow_up_directive_record(&directives, &source_task.work_id) {
        return Ok(None);
    }

    let task_title = build_task_title_from_instruction(follow_up_draft);
    let mut structured_fields = parse_directive_structured_fields(follow_up_draft, &task_title);
    structured_fields = enforce_feature_development_structured_fields(structured_fields);
    validate_required_structured_fields(&structured_fields)?;
    let directive_dod = build_directive_based_dod(&structured_fields, true);
    let structured_fields_for_record =
        (!structured_fields.is_empty()).then_some(structured_fields.clone());

    let now = Utc::now().to_rfc3339();
    let due_by = (Utc::now() + chrono::Duration::hours(24)).to_rfc3339();
    let directive_id = format!("directive-auto-follow-up-{}", uuid::Uuid::new_v4());
    let risk_level = source_task
        .risk_level
        .clone()
        .unwrap_or_else(|| normalize_task_risk(source_task));

    directives.insert(
        0,
        DirectiveRecord {
            directive_id: directive_id.clone(),
            workdir: workdir.to_string(),
            issued_by: "system-auto-follow-up".to_string(),
            instruction: follow_up_draft.to_string(),
            structured_fields: structured_fields_for_record,
            priority: "high".to_string(),
            operating_mode: operating_mode.to_string(),
            risk_level: risk_level.clone(),
            status: DIRECTIVE_STATUS_ROUTED.to_string(),
            target_chiefs: vec![source_task.assignee.clone()],
            due_by: due_by.clone(),
            created_at: now.clone(),
            updated_at: now.clone(),
        },
    );
    write_directive_records_for_paths(paths, &directives).await?;

    let mut tasks = repository.read_tasks(paths).await?;
    let work_id = next_follow_up_work_id(&tasks, &source_task.work_id);
    tasks.push(WorkTask {
        work_id: work_id.clone(),
        title: task_title.clone(),
        dod: directive_dod,
        goal: structured_fields.goal.clone(),
        target_files: structured_fields.target_files.clone(),
        verification_commands: structured_fields.verification_commands.clone(),
        non_goals: structured_fields.non_goals.clone(),
        work_execution_mode: Some("single".to_string()),
        assignee: source_task.assignee.clone(),
        status: "pending".to_string(),
        directive_id: Some(directive_id.clone()),
        risk_level: Some(risk_level.clone()),
        due_by: Some(due_by),
        execution_mode: None,
    });
    write_tasks_with_merge(repository, paths, &tasks).await?;

    if let Err(err) = append_auto_approval_events(
        paths,
        workdir,
        &directive_id,
        &work_id,
        operating_mode,
        &risk_level,
        policy_hash,
        &source_task.assignee,
        "system-auto-follow-up",
        metrics_max_entries,
    )
    .await
    {
        tracing::warn!(
            "auto follow-up approval event append failed (directiveId={}, workId={}): {}",
            directive_id, work_id, err
        );
    }

    let _ = append_metrics_event(
        paths,
        json!({
            "eventType": "directive.auto-follow-up.created",
            "timestamp": Utc::now().to_rfc3339(),
            "workdir": workdir,
            "directiveId": directive_id,
            "workId": work_id,
            "originWorkId": source_task.work_id,
            "operatingMode": operating_mode,
            "riskLevel": risk_level,
            "policyHash": policy_hash,
        }),
        metrics_max_entries,
    )
    .await;

    Ok(Some(AutoFollowUpRegistrationResult {
        directive_id,
        work_id,
    }))
}

pub(super) fn is_active_directive_status_for_follow_up(status: &str) -> bool {
    let normalized = status.trim().to_lowercase();
    normalized == DIRECTIVE_STATUS_SUBMITTED || normalized == DIRECTIVE_STATUS_ROUTED
}

pub(super) fn has_follow_up_directive_record(directives: &[DirectiveRecord], work_id: &str) -> bool {
    let marker = follow_up_directive_marker(work_id).to_lowercase();
    let work_id_lower = work_id.to_lowercase();

    directives.iter().any(|directive| {
        if !is_active_directive_status_for_follow_up(&directive.status) {
            return false;
        }

        is_runtime_control_split_backlog_follow_up_instruction(
            directive.instruction.as_str(),
            work_id_lower.as_str(),
            marker.as_str(),
        )
    })
}

pub(super) fn has_related_follow_up_directive_record(directives: &[DirectiveRecord], work_id: &str) -> bool {
    let marker = follow_up_directive_marker(work_id).to_lowercase();
    let work_id_lower = work_id.to_lowercase();

    directives.iter().any(|directive| {
        if !is_active_directive_status_for_follow_up(&directive.status) {
            return false;
        }

        let normalized_instruction = directive.instruction.to_lowercase();
        normalized_instruction.contains(marker.as_str())
            || (is_follow_up_instruction(directive.instruction.as_str())
                && normalized_instruction.contains(work_id_lower.as_str()))
    })
}

pub(super) fn find_next_runnable_task_index_for_follow_up_chain(
    tasks: &[WorkTask],
    current_index: usize,
) -> Option<usize> {
    find_next_runnable_task_index(tasks, current_index + 1).or_else(|| {
        find_next_runnable_task_index(tasks, 0).filter(|candidate| *candidate != current_index)
    })
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn ensure_compound_follow_up_directive(
    repository: &Arc<dyn RuntimeRepository>,
    paths: &RuntimePaths,
    workdir: &Path,
    workdir_key: &str,
    completed_work_id: &str,
    completed_work_title: &str,
    operating_mode: &str,
    completed_risk_level: &str,
    policy_hash: &str,
    logs: &Arc<RwLock<LogBuffers>>,
    push_tx: &broadcast::Sender<WsPushEvent>,
    metrics_max_entries: usize,
) -> FollowUpDirectiveEnsureStatus {
    let Some(follow_up) =
        build_compound_follow_up_suggestion(workdir, completed_work_id, completed_work_title).await
    else {
        return FollowUpDirectiveEnsureStatus::default();
    };

    let has_follow_up = match read_directive_records_for_paths(paths).await {
        Ok(directives) => has_related_follow_up_directive_record(&directives, completed_work_id),
        Err(err) => {
            let error_line = format!(
                "follow-up directive read error (workId={}): {}",
                completed_work_id, err
            );
            push_stderr(logs, error_line.clone()).await;
            push_log_message(push_tx, workdir_key, "stderr", &error_line);
            false
        }
    };
    if has_follow_up {
        return FollowUpDirectiveEnsureStatus {
            ready: true,
            enqueued: false,
        };
    }

    let follow_up_priority = if completed_risk_level == RISK_LEVEL_HIGH {
        "high"
    } else {
        "medium"
    };
    match enqueue_server_follow_up_directive(
        repository,
        paths,
        workdir_key,
        &follow_up.directive_draft,
        operating_mode,
        completed_risk_level,
        follow_up_priority,
        metrics_max_entries,
    )
    .await
    {
        Ok((directive_id, created_work_ids)) => {
            let line = format!(
                "[{}] [follow-up-auto] COMPOUND 후속 directive 자동 등록: workId={} directiveId={} workIds={}",
                Utc::now().to_rfc3339(),
                completed_work_id,
                directive_id,
                summarize_paths(&created_work_ids, 6),
            );
            push_stdout(logs, line.clone()).await;
            push_log_message(push_tx, workdir_key, "stdout", &line);
            let _ = append_metrics_event(
                paths,
                json!({
                    "eventType": "followup.auto.enqueued",
                    "timestamp": Utc::now().to_rfc3339(),
                    "workdir": workdir_key.to_string(),
                    "originWorkId": completed_work_id.to_string(),
                    "directiveId": directive_id,
                    "operatingMode": operating_mode.to_string(),
                    "riskLevel": completed_risk_level.to_string(),
                    "policyHash": policy_hash.to_string(),
                }),
                metrics_max_entries,
            )
            .await;
            FollowUpDirectiveEnsureStatus {
                ready: true,
                enqueued: true,
            }
        }
        Err(err) => {
            let message = err.to_string();
            let lower = message.to_lowercase();
            if lower.contains("유사 follow-up directive 반복 감지")
                || lower.contains("follow-up directive 반복 감지")
            {
                let line = format!(
                    "[{}] [follow-up-auto] 이미 유사 후속 directive가 있어 자동 등록을 생략했습니다: workId={} detail={}",
                    Utc::now().to_rfc3339(),
                    completed_work_id,
                    truncate_with_ellipsis(&message, 220)
                );
                push_stdout(logs, line.clone()).await;
                push_log_message(push_tx, workdir_key, "stdout", &line);
                return FollowUpDirectiveEnsureStatus {
                    ready: true,
                    enqueued: false,
                };
            }

            let line = format!(
                "follow-up auto submit failed (workId={}): {}",
                completed_work_id,
                truncate_with_ellipsis(&message, 220)
            );
            push_stderr(logs, line.clone()).await;
            push_log_message(push_tx, workdir_key, "stderr", &line);
            let _ = append_metrics_event(
                paths,
                json!({
                    "eventType": "followup.auto.failed",
                    "timestamp": Utc::now().to_rfc3339(),
                    "workdir": workdir_key.to_string(),
                    "originWorkId": completed_work_id.to_string(),
                    "operatingMode": operating_mode.to_string(),
                    "riskLevel": completed_risk_level.to_string(),
                    "policyHash": policy_hash.to_string(),
                    "reason": message,
                    "reasonCodes": ["FollowUpDirectiveSubmitFailed"],
                    "failureKind": "FollowUpDirectiveSubmitFailed",
                }),
                metrics_max_entries,
            )
            .await;
            FollowUpDirectiveEnsureStatus {
                ready: false,
                enqueued: false,
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn enqueue_server_follow_up_directive(
    repository: &Arc<dyn RuntimeRepository>,
    paths: &RuntimePaths,
    workdir_key: &str,
    instruction: &str,
    operating_mode: &str,
    risk_level: &str,
    priority: &str,
    metrics_max_entries: usize,
) -> Result<(String, Vec<String>), ApplicationError> {
    let raw_instruction = normalize_agent_field(instruction, "instruction")?;
    let task_title = build_task_title_from_instruction(&raw_instruction);
    let mut directives = read_directive_records_for_paths(paths).await?;
    if is_follow_up_instruction(&raw_instruction)
        && !parse_follow_up_repeat_confirmation(&raw_instruction)
        && let Some(repeated_directive_id) =
            find_repeated_follow_up_directive_id(&directives, &raw_instruction, &task_title)
    {
        return Err(ApplicationError::Validation(format!(
            "유사 follow-up directive 반복 감지: {}. 자동 생성은 중단합니다. 계속하려면 instruction에 `confirmRepeat: true`를 추가해 다시 제출해 주세요.",
            repeated_directive_id
        )));
    }

    let prepared = prepare_directive_instruction_from_fields(
        &raw_instruction,
        risk_level,
        parse_directive_structured_fields(&raw_instruction, &task_title),
        &[],
        None,
        false,
    )?;
    let normalized_instruction = prepared.normalized_instruction;
    let structured_fields = prepared.structured_fields;
    let directive_dod = build_directive_based_dod(&structured_fields, false);
    let structured_fields_for_record =
        (!structured_fields.is_empty()).then_some(structured_fields.clone());

    let normalized_priority = normalize_priority(priority)?;
    let normalized_risk_level = normalize_risk_level(Some(risk_level.to_string()))?;
    let normalized_operating_mode = normalize_operating_mode(operating_mode)?;

    let settings = repository.read_user_agents().await?;
    let agents = settings
        .workdirs
        .get(workdir_key)
        .cloned()
        .unwrap_or_default();
    if agents.is_empty() {
        return Err(ApplicationError::Validation(
            "현재 workdir에 등록된 에이전트가 없습니다. 에이전트를 먼저 생성해 주세요.".to_string(),
        ));
    }
    let routed_chiefs =
        resolve_directive_target_chiefs(&agents, &Vec::new(), &normalized_instruction)?;
    if routed_chiefs.is_empty() {
        return Err(ApplicationError::Validation(
            "follow-up directive를 라우팅할 chief를 찾지 못했습니다.".to_string(),
        ));
    }

    let now = Utc::now().to_rfc3339();
    let due_by = (Utc::now() + chrono::Duration::hours(24)).to_rfc3339();
    let directive_id = format!("directive-{}", uuid::Uuid::new_v4());
    directives.insert(
        0,
        DirectiveRecord {
            directive_id: directive_id.clone(),
            workdir: workdir_key.to_string(),
            issued_by: "system-auto-followup".to_string(),
            instruction: normalized_instruction.clone(),
            structured_fields: structured_fields_for_record,
            priority: normalized_priority,
            operating_mode: normalized_operating_mode.clone(),
            risk_level: normalized_risk_level.clone(),
            status: DIRECTIVE_STATUS_ROUTED.to_string(),
            target_chiefs: routed_chiefs.iter().map(|item| item.id.clone()).collect(),
            due_by: due_by.clone(),
            created_at: now.clone(),
            updated_at: now.clone(),
        },
    );
    write_directive_records_for_paths(paths, &directives).await?;

    let mut tasks = repository.read_tasks(paths).await?;
    let reports_to_map = build_effective_reports_to_map(&agents);
    let policy_hash = read_policy_hash_for_paths(paths).await?;
    let runtime_settings = normalize_runtime_user_settings(repository.read_user_settings().await?);
    let mut created_work_ids = Vec::<String>::new();

    for (index, chief) in routed_chiefs.iter().enumerate() {
        let timestamp_suffix = work_id_timestamp_suffix();
        let work_id = format!(
            "work-{}-{}-{}",
            directive_id.chars().skip(10).take(8).collect::<String>(),
            index + 1,
            timestamp_suffix
        );
        created_work_ids.push(work_id.clone());
        tasks.push(WorkTask {
            work_id: work_id.clone(),
            title: task_title.clone(),
            dod: directive_dod.clone(),
            goal: structured_fields.goal.clone(),
            target_files: structured_fields.target_files.clone(),
            verification_commands: structured_fields.verification_commands.clone(),
            non_goals: structured_fields.non_goals.clone(),
            work_execution_mode: structured_fields.work_execution_mode.clone(),
            assignee: chief.id.clone(),
            status: "pending".to_string(),
            directive_id: Some(directive_id.clone()),
            risk_level: Some(normalized_risk_level.clone()),
            due_by: Some(due_by.clone()),
            execution_mode: None,
        });

        let chief_group_id = resolve_group_root_id(&chief.id, &reports_to_map);
        let _ = append_metrics_event(
            paths,
            json!({
                "eventType": "directive.routed",
                "timestamp": Utc::now().to_rfc3339(),
                "workdir": workdir_key.to_string(),
                "directiveId": directive_id.clone(),
                "workId": work_id.clone(),
                "actorType": "system",
                "actorId": "followup-orchestrator",
                "targetChief": chief.id.clone(),
                "chiefGroupId": chief_group_id,
                "operatingMode": normalized_operating_mode.clone(),
                "riskLevel": normalized_risk_level.clone(),
                "policyHash": policy_hash.clone(),
            }),
            metrics_max_entries,
        )
        .await;

        if runtime_settings.execution.directive_auto_approve {
            append_auto_approval_events(
                paths,
                workdir_key,
                &directive_id,
                &work_id,
                &normalized_operating_mode,
                &normalized_risk_level,
                &policy_hash,
                &chief.id,
                "system-auto-followup",
                metrics_max_entries,
            )
            .await?;
        }
    }

    write_tasks_with_merge(repository, paths, &tasks).await?;
    Ok((directive_id, created_work_ids))
}

// ─── Task readjustment ─────────────────────────────────────────────────────

pub(super) fn has_open_readjustment_task(tasks: &[WorkTask], source_work_id: &str) -> bool {
    let marker = format!("[READJUST:{}]", source_work_id);
    tasks
        .iter()
        .any(|task| task.title.contains(&marker) && !is_done_task_status(&task.status))
}

pub(super) fn work_readjust_depth(work_id: &str) -> usize {
    work_id.matches("-readjust-").count()
}

pub(super) fn resolve_max_readjust_depth() -> usize {
    env::var("AGENT_COMPANY_MAX_READJUST_DEPTH")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .map(|value| value.min(32))
        .unwrap_or(3)
}

pub(super) fn is_readjust_depth_within_limit(source_work_id: &str, max_depth: usize) -> bool {
    work_readjust_depth(source_work_id) < max_depth
}

pub(super) fn next_readjustment_work_id(tasks: &[WorkTask], source_work_id: &str) -> String {
    let base = format!("{}-readjust-{}", source_work_id, work_id_timestamp_suffix());
    if !tasks.iter().any(|task| task.work_id == base) {
        return base;
    }

    let mut index = 2usize;
    loop {
        let candidate = format!("{}-{}", base, index);
        if !tasks.iter().any(|task| task.work_id == candidate) {
            return candidate;
        }
        index += 1;
    }
}

pub(super) fn build_readjustment_task(source: &WorkTask, new_work_id: String, reason: &str) -> WorkTask {
    let root_reason = truncate_with_ellipsis(reason, 180);
    let marker = format!("[READJUST:{}]", source.work_id);
    let title = truncate_with_ellipsis(&format!("{} {}", marker, source.title), 120);
    let fallback_due_by = (Utc::now() + chrono::Duration::hours(24)).to_rfc3339();
    let mut dod = vec![
        "기존 blocked work를 직접 보정하지 않고 새 task로 재조정한다.".to_string(),
        "프로젝트 소스 코드(.agentCompany/ 밖) 변경과 검증 결과를 남긴다.".to_string(),
        format!("실패 원인 교정: {}", root_reason),
        "실행 경로/권한/시스템 리소스를 점검한다.".to_string(),
        "동시 실행 수를 제한한 뒤 재시도한다.".to_string(),
        "복구 결과와 재실행 로그를 보고한다.".to_string(),
    ];

    if task_requires_runtime_control_split_backlog_gate(source) {
        dod.push(
            "승인 게이트 조건: runtime_control.rs 분할 백로그를 COMPOUND 후속 directive로 등록한 뒤 CYCLE_END 승인을 진행한다."
                .to_string(),
        );
    }

    WorkTask {
        work_id: new_work_id,
        title,
        dod,
        goal: source.goal.clone(),
        target_files: source.target_files.clone(),
        verification_commands: source.verification_commands.clone(),
        non_goals: source.non_goals.clone(),
        work_execution_mode: Some("single".to_string()),
        assignee: source.assignee.clone(),
        status: "pending".to_string(),
        directive_id: source.directive_id.clone(),
        risk_level: source.risk_level.clone(),
        due_by: source.due_by.clone().or(Some(fallback_due_by)),
        execution_mode: source.execution_mode.clone(),
    }
}

// ─── Experience & reflection ───────────────────────────────────────────────

/// CYCLE_END 이후 백그라운드에서 EpisodeRecord를 저장하고 반성문을 생성한다.
pub(super) async fn run_experience_and_reflection(args: ExperienceReflectionSpawnArgs) {
    let ExperienceReflectionSpawnArgs {
        work_id,
        task_title,
        directive_id,
        assignee,
        workdir,
        company_dir,
        paths,
        rag_engine_root,
        push_tx,
        workdir_string,
        logs,
        verification_commands,
        changed_files,
        execution_mode,
    } = args;

    // 1. file_accuracy 읽기
    let file_accuracy = experience_store::read_last_file_accuracy(&paths, &work_id).await;

    // Phase R5: plan-confidence.json에서 pre_confidence 읽기
    let (pre_confidence, uncertainty_areas) = {
        let conf_path = workdir
            .join(".agentCompany")
            .join("work")
            .join(&work_id)
            .join("plan-confidence.json");
        if let Ok(raw) = tokio::fs::read_to_string(&conf_path).await {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                let pre = val.get("confidenceScore").and_then(|v| v.as_u64()).map(|v| v as u32);
                let areas: Vec<String> = val
                    .get("uncertaintyAreas")
                    .and_then(|v| v.as_array())
                    .map(|arr| arr.iter().filter_map(|v| v.as_str().map(String::from)).collect())
                    .unwrap_or_default();
                (pre, areas)
            } else {
                (None, Vec::new())
            }
        } else {
            (None, Vec::new())
        }
    };
    // Phase R5: post_confidence = file_accuracy 기반 (Success → accuracy*100, 없으면 70)
    let post_confidence = Some(
        file_accuracy.map(|acc| (acc * 100.0).round().min(100.0) as u32).unwrap_or(70)
    );

    // 2. EpisodeRecord 구성 및 저장
    let episode = experience_store::EpisodeRecord {
        work_id: work_id.clone(),
        directive_id,
        task_title: task_title.clone(),
        assignee,
        outcome: experience_store::EpisodeOutcome::Success,
        file_accuracy,
        verification_passed: None,
        insights: Vec::new(),
        kb_patches: Vec::new(),
        changed_files,
        execution_mode,
        pre_confidence,
        post_confidence,
        uncertainty_areas,
        created_at: Utc::now().to_rfc3339(),
    };

    if let Err(err) = experience_store::save_episode(&workdir, &episode).await {
        let msg = format!(
            "[experience-store] 저장 실패 (work_id={}): {}",
            work_id, err
        );
        push_stdout(&logs, msg.clone()).await;
        push_log_message(&push_tx, &workdir_string, "stderr", &msg);
    } else {
        // Phase 14: 성공 사이클의 검증 명령어 학습
        if !verification_commands.is_empty() {
            experience_store::save_learned_verifications(&workdir, &verification_commands).await;
        }

        // Phase 44: 성공 에피소드 전문성 태깅 업데이트 (백그라운드)
        {
            let exp_workdir = workdir.clone();
            let exp_episode = episode.clone();
            tokio::spawn(async move {
                experience_store::update_agent_expertise(&exp_workdir, &exp_episode).await;
            });
        }
    }

    // Phase 50: 에피소드 10개마다 성능 보고서 자동 생성 (백그라운드)
    {
        let perf_workdir = workdir.clone();
        tokio::spawn(async move {
            experience_store::maybe_generate_performance_report(&perf_workdir).await;
        });
    }

    // Learning Engine: 에피소드 10개마다 학습 데이터 자동 추출 (백그라운드)
    {
        let ep_count_for_learning = experience_store::count_episodes(&workdir).await;
        if ep_count_for_learning > 0 && ep_count_for_learning % 10 == 0 {
            let le_workdir = workdir.clone();
            let le_logs = logs.clone();
            let le_push_tx = push_tx.clone();
            let le_workdir_string = workdir_string.clone();
            tokio::spawn(async move {
                trigger_learning_data_extraction(
                    &le_workdir,
                    &le_logs,
                    &le_push_tx,
                    &le_workdir_string,
                )
                .await;
            });
        }
    }

    // Layer 4: 에피소드 10개마다 프롬프트 진화 실행 (백그라운드)
    {
        let ep_count_for_evo = experience_store::count_episodes(&workdir).await;
        if ep_count_for_evo > 0 && ep_count_for_evo % 10 == 0 {
            let evo_workdir = workdir_string.clone();
            let evo_push_tx = push_tx.clone();
            tokio::spawn(async move {
                if let Some(learning_root) = discover_learning_engine_root() {
                    if let Some(uv_bin) = resolve_uv_binary_runtime() {
                        let project_arg = learning_root.to_string_lossy().to_string();
                        let output = tokio::process::Command::new(&uv_bin)
                            .args([
                                "run", "--project", &project_arg,
                                "-m", "learning_engine.evo.inference",
                                "evolve", "--workdir", &evo_workdir,
                            ])
                            .stdout(std::process::Stdio::piped())
                            .stderr(std::process::Stdio::piped())
                            .output()
                            .await;

                        if let Ok(out) = output {
                            let stdout = String::from_utf8_lossy(&out.stdout);
                            let msg = if out.status.success() {
                                format!("Prompt evolution complete: {}", stdout.trim().chars().take(200).collect::<String>())
                            } else {
                                "Prompt evolution skipped (no population or insufficient data)".to_string()
                            };
                            push_log_message(&evo_push_tx, &evo_workdir, "system", &msg);
                        }
                    }
                }
            });
        }
    }

    // Layer 5: 에피소드 20개마다 병목 분석 + Self-Directive 생성 (백그라운드)
    {
        let ep_count_for_meta = experience_store::count_episodes(&workdir).await;
        if ep_count_for_meta > 0 && ep_count_for_meta % 20 == 0 {
            let meta_workdir = workdir_string.clone();
            let meta_push_tx = push_tx.clone();
            tokio::spawn(async move {
                if let Some(learning_root) = discover_learning_engine_root() {
                    if let Some(uv_bin) = resolve_uv_binary_runtime() {
                        let project_arg = learning_root.to_string_lossy().to_string();
                        let output = tokio::process::Command::new(&uv_bin)
                            .args([
                                "run", "--project", &project_arg,
                                "-m", "learning_engine.meta.inference",
                                "analyze", "--workdir", &meta_workdir,
                            ])
                            .stdout(std::process::Stdio::piped())
                            .stderr(std::process::Stdio::piped())
                            .output()
                            .await;

                        if let Ok(out) = output {
                            if out.status.success() {
                                let stdout = String::from_utf8_lossy(&out.stdout);
                                if let Ok(val) = serde_json::from_str::<serde_json::Value>(stdout.trim()) {
                                    let bn_count = val["bottleneck_count"].as_u64().unwrap_or(0);
                                    let dir_count = val["directive_count"].as_u64().unwrap_or(0);
                                    if bn_count > 0 {
                                        push_log_message(
                                            &meta_push_tx, &meta_workdir, "system",
                                            &format!(
                                                "[Meta-Learning] 병목 {}건 감지, Self-Directive {}건 생성. 대시보드에서 확인/승인하세요.",
                                                bn_count, dir_count
                                            ),
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            });
        }
    }

    // Phase 9: 에피소드 5개마다 consolidated-insights.md 재생성 (백그라운드)
    {
        let ep_count = experience_store::count_episodes(&workdir).await;
        if ep_count > 0 && ep_count % 5 == 0 {
            let c_workdir = workdir.clone();
            let c_push_tx = push_tx.clone();
            let c_workdir_string = workdir_string.clone();
            let c_logs = logs.clone();
            tokio::spawn(async move {
                reflection_engine::consolidate_insights(
                    c_workdir,
                    c_push_tx,
                    c_workdir_string,
                    c_logs,
                )
                .await;
            });
        }
    }

    // 3. 최근 5개 에피소드 로드 (현재 에피소드 제외)
    let mut recent = experience_store::load_recent_episodes(&workdir, 6).await;
    recent.retain(|ep| ep.work_id != work_id);
    recent.truncate(5);

    // 4. 반성문 생성 및 저장
    let reflection_result =
        reflection_engine::run_reflection_pass(reflection_engine::ReflectionArgs {
            work_id: work_id.clone(),
            task_title,
            episode,
            recent_episodes: recent,
            workdir: workdir.clone(),
            company_dir: company_dir.clone(),
            rag_engine_root: rag_engine_root.clone(),
            push_tx: push_tx.clone(),
            workdir_string: workdir_string.clone(),
            logs: logs.clone(),
            failure_kind: None,
            retry_count: 0,
            verification_excerpt: None,
        })
        .await;

    // 5. 에피소드에 insights / kb_patches 기록
    if let Some((kb_patch, insights)) = reflection_result {
        let _ = experience_store::update_episode_insights(
            &workdir,
            &work_id,
            insights.clone(),
            vec![kb_patch.clone()],
        )
        .await;

        // Phase 19: Auto KB Patch — insights를 knowledge-base/history/auto-insights-YYYYMM.md에 자동 패치
        if !insights.is_empty() {
            append_auto_insights_to_kb(
                &company_dir,
                &work_id,
                &insights,
                &push_tx,
                &workdir_string,
                &logs,
            )
            .await;
        }
    }

    // 6. learned-patterns RAG 재인덱싱
    let reindex_msg = format!(
        "[history-reindex] learned-patterns 재인덱싱 큐잉: trigger=reflection:{}",
        work_id
    );
    push_stdout(&logs, reindex_msg.clone()).await;
    push_log_message(&push_tx, &workdir_string, "stdout", &reindex_msg);
    dispatch_history_reindex(HistoryReindexDispatchArgs {
        rag_engine_root,
        workdir,
        company_dir,
        workdir_string,
        push_tx,
        logs,
        trigger: format!("reflection:{work_id}"),
    })
    .await;
}

/// Phase 21: 마지막 커밋에서 변경된 파일 목록을 반환한다 (`git diff HEAD~1 --name-only`).
/// 실패하거나 히스토리가 없으면 빈 목록을 반환한다.
pub(super) async fn read_last_commit_changed_files(workdir: &std::path::Path) -> Vec<String> {
    let Ok(output) = tokio::process::Command::new("git")
        .args(["diff", "HEAD~1", "--name-only"])
        .current_dir(workdir)
        .output()
        .await
    else {
        return vec![];
    };
    if !output.status.success() {
        return vec![];
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .take(30)
        .collect()
}

/// Phase 19: 반성문 insights를 knowledge-base/history/auto-insights-YYYYMM.md에 누적 기록한다.
pub(super) async fn append_auto_insights_to_kb(
    company_dir: &std::path::Path,
    work_id: &str,
    insights: &[String],
    push_tx: &broadcast::Sender<WsPushEvent>,
    workdir_string: &str,
    logs: &Arc<RwLock<LogBuffers>>,
) {
    let month = Utc::now().format("%Y-%m").to_string();
    let kb_history_dir = company_dir.join("knowledge-base").join("history");
    let _ = tokio::fs::create_dir_all(&kb_history_dir).await;
    let file_path = kb_history_dir.join(format!("auto-insights-{}.md", month));

    // 기존 파일 읽기 (없으면 헤더 생성)
    let existing = tokio::fs::read_to_string(&file_path)
        .await
        .unwrap_or_else(|_| {
            format!(
                "# Auto-Insights {}\n\nRuntime에서 자동으로 누적된 교훈 목록.\n\n",
                month
            )
        });

    // 새 항목 구성
    let timestamp = Utc::now().format("%Y-%m-%d %H:%M UTC").to_string();
    let mut new_entries = format!("## {} (`{}`)\n\n", timestamp, work_id);
    for insight in insights {
        let trimmed = insight.trim();
        if !trimmed.is_empty() {
            new_entries.push_str(&format!("- {}\n", trimmed));
        }
    }
    new_entries.push('\n');

    let updated = format!("{}{}", existing.trim_end(), &format!("\n\n{}", new_entries));

    if let Err(err) = tokio::fs::write(&file_path, updated).await {
        let msg = format!(
            "[auto-kb-patch] 파일 쓰기 실패 ({}): {}",
            file_path.display(),
            err
        );
        push_stdout(logs, msg.clone()).await;
        push_log_message(push_tx, workdir_string, "stderr", &msg);
    } else {
        let msg = format!(
            "[auto-kb-patch] insights {}건 → knowledge-base/history/auto-insights-{}.md",
            insights.len(),
            month
        );
        push_stdout(logs, msg.clone()).await;
        push_log_message(push_tx, workdir_string, "stdout", &msg);
    }
}

/// Learning Engine: 에피소드/메트릭 데이터를 ML feature parquet로 변환한다.
/// `uv run --project <learning-engine> learning_engine/cli.py extract --workdir <workdir>`
pub(super) async fn trigger_learning_data_extraction(
    workdir: &std::path::Path,
    logs: &Arc<RwLock<LogBuffers>>,
    push_tx: &broadcast::Sender<WsPushEvent>,
    workdir_string: &str,
) {
    let Some(learning_root) = discover_learning_engine_root() else {
        tracing::debug!(
            "[learning-engine] root not found, skipping feature extraction (set AGENT_COMPANY_LEARNING_ENGINE_ROOT)"
        );
        return;
    };

    let Some(uv_bin) = resolve_uv_binary_runtime() else {
        tracing::debug!("[learning-engine] uv binary not found, skipping");
        return;
    };

    let project_arg = learning_root.to_string_lossy().to_string();
    let cli_path = learning_root
        .join("learning_engine")
        .join("cli.py")
        .to_string_lossy()
        .to_string();
    let workdir_arg = workdir.to_string_lossy().to_string();

    let msg = format!(
        "[learning-engine] feature extraction started: workdir={}",
        workdir_arg
    );
    push_stdout(logs, msg.clone()).await;
    push_log_message(push_tx, workdir_string, "stdout", &msg);

    let result = tokio::process::Command::new(&uv_bin)
        .args([
            "run",
            "--project",
            &project_arg,
            &cli_path,
            "extract",
            "--workdir",
            &workdir_arg,
        ])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .output()
        .await;

    match result {
        Ok(output) => {
            let status = output.status;
            let stdout_str = String::from_utf8_lossy(&output.stdout);
            let stderr_str = String::from_utf8_lossy(&output.stderr);
            if status.success() {
                let msg = format!(
                    "[learning-engine] feature extraction done: workdir={}",
                    workdir_arg
                );
                push_stdout(logs, msg.clone()).await;
                push_log_message(push_tx, workdir_string, "stdout", &msg);
            } else {
                let msg = format!(
                    "[learning-engine] extraction failed ({}): stdout={}, stderr={}",
                    format_exit_status_detail(&status),
                    stdout_str.trim(),
                    stderr_str.trim()
                );
                push_stdout(logs, msg.clone()).await;
                push_log_message(push_tx, workdir_string, "stderr", &msg);
            }
        }
        Err(err) => {
            let msg = format!("[learning-engine] extraction spawn error: {err}");
            push_stdout(logs, msg.clone()).await;
            push_log_message(push_tx, workdir_string, "stderr", &msg);
        }
    }
}
