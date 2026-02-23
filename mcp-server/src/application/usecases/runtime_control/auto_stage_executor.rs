use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
};

use tokio::{
    process::Command,
    sync::{Mutex, broadcast, oneshot},
};

use crate::{
    application::ports::outbound::{RuntimeExecutionSettings, RuntimeUserAgent},
    domain::runtime::{
        entities::WorkTask,
        instruction_policy::{InstructionPolicyContext, build_agent_instruction},
        rag_context_policy::truncate_with_ellipsis,
    },
};

#[allow(clippy::too_many_arguments)]
pub(super) async fn execute_auto_stage_command(
    push_tx: &broadcast::Sender<super::WsPushEvent>,
    execution_state: &Arc<Mutex<super::RuntimeExecutionState>>,
    workdir: &Path,
    active_task: &WorkTask,
    stage: &str,
    selected_agent: &RuntimeUserAgent,
    operating_mode: &str,
    policy_hash: &str,
    execution_settings: &RuntimeExecutionSettings,
    enforce_work_change: bool,
    log_tail_path: Option<PathBuf>,
) -> super::CommandExecutionOutcome {
    let workdir_path = workdir.to_path_buf();
    let workdir_string = workdir_path.to_string_lossy().to_string();
    let request_id = format!("auto-{}", uuid::Uuid::new_v4());
    let stage_started_at = std::time::Instant::now();

    let provider_binary = match super::resolve_provider_binary(&selected_agent.r#type) {
        Ok(value) => value,
        Err(error) => {
            super::push_agent_stream_message(
                push_tx,
                &workdir_string,
                &selected_agent.id,
                &request_id,
                "stderr",
                format!("자동 실행 provider 결정 실패: {}", error),
            );
            return super::CommandExecutionOutcome::failed(format!(
                "자동 실행 provider 결정 실패: {}",
                error
            ));
        }
    };

    if !super::is_binary_installed(&provider_binary) {
        super::push_agent_stream_message(
            push_tx,
            &workdir_string,
            &selected_agent.id,
            &request_id,
            "stderr",
            format!(
                "자동 실행 건너뜀: `{}` CLI가 설치되어 있지 않습니다.",
                provider_binary
            ),
        );
        return super::CommandExecutionOutcome::failed(format!(
            "자동 실행 불가: `{}` CLI가 설치되어 있지 않습니다.",
            provider_binary
        ));
    }

    // 이번 스테이지 산출물을 저장할 디렉터리를 미리 생성한다.
    // 에이전트는 outputDir 경로를 받아 문서·보고서·아티팩트를 이곳에 기록한다.
    let work_output_dir = workdir
        .join(".agentCompany")
        .join("work")
        .join(&active_task.work_id)
        .join(stage.to_lowercase())
        .join(&selected_agent.id);
    let _ = tokio::fs::create_dir_all(&work_output_dir).await;
    let output_dir_str = work_output_dir.to_string_lossy().to_string();

    let raw_command = super::build_auto_stage_command(
        active_task,
        stage,
        selected_agent,
        operating_mode,
        policy_hash,
        &output_dir_str,
    );
    let command_with_language = build_agent_instruction(
        &raw_command,
        InstructionPolicyContext {
            org_level: selected_agent.org_level.as_str(),
            stage,
            language: Some("한국어"),
        },
    );
    let cli_args =
        match super::resolve_cli_args(&provider_binary, &command_with_language, execution_settings)
        {
            Ok(value) => value,
            Err(error) => {
                super::push_agent_stream_message(
                    push_tx,
                    &workdir_string,
                    &selected_agent.id,
                    &request_id,
                    "stderr",
                    format!("자동 실행 명령 생성 실패: {}", error),
                );
                return super::CommandExecutionOutcome::failed(format!(
                    "자동 실행 명령 생성 실패: {}",
                    error
                ));
            }
        };

    let timeout_ms = super::resolve_cli_timeout_ms(execution_settings);
    let (cancel_tx, cancel_rx) = oneshot::channel::<String>();
    let pre_worktree_changed_paths = if stage == "WORK" && enforce_work_change {
        read_git_changed_paths(&workdir_path).await
    } else {
        None
    };

    {
        let mut state = execution_state.lock().await;
        state.active_commands.insert(
            request_id.clone(),
            super::ActiveCommand {
                workdir: workdir_path.clone(),
                agent: selected_agent.id.clone(),
                cancel_tx: Some(cancel_tx),
            },
        );
    }

    // CLI stdout을 UI 스트림과 함께 work_output_dir/output.md 파일에도 저장한다.
    // 병렬 실행 충돌을 피하기 위해 stage/agent-id 단위 경로로 분리한다.
    let stdout_capture_path = Some(work_output_dir.join("output.md"));

    super::push_agent_stream_message(
        push_tx,
        &workdir_string,
        &selected_agent.id,
        &request_id,
        "system",
        format!(
            "자동 실행 준비: stage={} workId={} agent={} provider={} timeoutMs={} enforceWorkChange={} outputDir={}",
            stage,
            active_task.work_id,
            selected_agent.id,
            provider_binary,
            timeout_ms,
            enforce_work_change,
            output_dir_str
        ),
    );

    let outcome = super::execute_agent_command(super::ExecuteAgentCommandArgs {
        push_tx: push_tx.clone(),
        workdir: workdir_path.clone(),
        stream_agent: selected_agent.id.clone(),
        command_label: format!("auto-stage:{}:{}", stage, active_task.work_id),
        provider_binary,
        request_id: request_id.clone(),
        cli_args,
        timeout_ms,
        cancel_rx,
        execution_state: execution_state.clone(),
        stdout_capture_path,
        log_tail_path,
    })
    .await;

    let stage_duration_ms = stage_started_at.elapsed().as_millis();
    let outcome_detail = outcome
        .message()
        .map(|value| truncate_with_ellipsis(value, 220))
        .unwrap_or_else(|| "ok".to_string());
    super::push_agent_stream_message(
        push_tx,
        &workdir_string,
        &selected_agent.id,
        &request_id,
        "system",
        format!(
            "자동 실행 완료: stage={} workId={} agent={} status={} durationMs={} detail={}",
            stage,
            active_task.work_id,
            selected_agent.id,
            if outcome.is_success() {
                "success"
            } else {
                "failed"
            },
            stage_duration_ms,
            outcome_detail
        ),
    );

    if stage != "WORK" || !outcome.is_success() || !enforce_work_change {
        return outcome;
    }

    let Some(before_paths) = pre_worktree_changed_paths else {
        super::push_agent_stream_message(
            push_tx,
            &workdir_string,
            &selected_agent.id,
            "work-change-verifier",
            "system",
            "WORK 소스 변경 검증을 건너뜀: git 상태를 읽지 못했습니다.",
        );
        return outcome;
    };

    let Some(after_paths) = read_git_changed_paths(&workdir_path).await else {
        super::push_agent_stream_message(
            push_tx,
            &workdir_string,
            &selected_agent.id,
            "work-change-verifier",
            "system",
            "WORK 소스 변경 검증을 건너뜀: 실행 후 git 상태를 읽지 못했습니다.",
        );
        return outcome;
    };

    let (new_source_paths, new_artifact_paths, new_runtime_internal_paths) =
        classify_new_work_changes(&before_paths, &after_paths, &active_task.work_id);
    if new_source_paths.is_empty() && new_artifact_paths.is_empty() {
        let runtime_summary = summarize_paths(&new_runtime_internal_paths, 6);
        super::push_agent_stream_message(
            push_tx,
            &workdir_string,
            &selected_agent.id,
            "work-change-verifier",
            "stderr",
            format!(
                "WORK 결과 반려: 프로젝트 소스 변경(.agentCompany/ 밖) 또는 outputDir 산출물 변경이 감지되지 않았습니다. \
신규 내부 상태 변경: {}",
                runtime_summary
            ),
        );
        return super::CommandExecutionOutcome::failed(
            "유효한 WORK 결과 변경(소스 또는 산출물)이 감지되지 않았습니다.".to_string(),
        );
    }

    if new_source_paths.is_empty() {
        super::push_agent_stream_message(
            push_tx,
            &workdir_string,
            &selected_agent.id,
            "work-change-verifier",
            "system",
            format!(
                "WORK 비코드 결과 확인: output artifact changes={}",
                summarize_paths(&new_artifact_paths, 8)
            ),
        );
        return outcome;
    }

    super::push_agent_stream_message(
        push_tx,
        &workdir_string,
        &selected_agent.id,
        "work-change-verifier",
        "system",
        format!(
            "WORK 소스 변경 확인: {}",
            summarize_paths(&new_source_paths, 8)
        ),
    );

    outcome
}

pub(super) async fn read_git_changed_paths(workdir: &Path) -> Option<HashSet<String>> {
    let output = Command::new("git")
        .arg("-C")
        .arg(workdir)
        .arg("status")
        .arg("--porcelain")
        .arg("--untracked-files=all")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .await
        .ok()?;
    if !output.status.success() {
        return None;
    }

    let raw = String::from_utf8_lossy(&output.stdout);
    let mut paths = HashSet::new();
    for line in raw.lines() {
        let Some(path) = normalize_git_status_path(line) else {
            continue;
        };
        paths.insert(path);
    }

    Some(paths)
}

pub(super) fn classify_new_work_changes(
    before: &HashSet<String>,
    after: &HashSet<String>,
    work_id: &str,
) -> (Vec<String>, Vec<String>, Vec<String>) {
    let mut source_paths = Vec::new();
    let mut artifact_paths = Vec::new();
    let mut runtime_internal_paths = Vec::new();

    for path in after.difference(before) {
        if is_runtime_internal_mutation_path(path) {
            runtime_internal_paths.push(path.clone());
            continue;
        }

        if is_work_output_artifact_path(path, work_id) {
            artifact_paths.push(path.clone());
            continue;
        }

        if path.starts_with(".agentCompany/") {
            continue;
        }

        source_paths.push(path.clone());
    }

    source_paths.sort();
    artifact_paths.sort();
    runtime_internal_paths.sort();
    (source_paths, artifact_paths, runtime_internal_paths)
}

pub(super) fn summarize_paths(paths: &[String], max_items: usize) -> String {
    if paths.is_empty() {
        return "-".to_string();
    }

    let shown = paths
        .iter()
        .take(max_items)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    if paths.len() <= max_items {
        return shown;
    }

    format!("{shown} ... (+{} more)", paths.len() - max_items)
}

fn normalize_git_status_path(line: &str) -> Option<String> {
    let trimmed = line.trim_end();
    if trimmed.len() < 4 {
        return None;
    }

    let mut candidate = trimmed[3..].trim();
    if candidate.is_empty() {
        return None;
    }

    if let Some((_, renamed_to)) = candidate.rsplit_once(" -> ") {
        candidate = renamed_to.trim();
    }

    let normalized = candidate.trim_matches('"').trim();
    if normalized.is_empty() {
        return None;
    }

    Some(normalized.to_string())
}

fn is_runtime_internal_mutation_path(path: &str) -> bool {
    path.starts_with(".agentCompany/state/")
        || path.starts_with(".agentCompany/logs/")
        || path.starts_with(".agentCompany/tasks/")
}

fn is_work_output_artifact_path(path: &str, work_id: &str) -> bool {
    path.starts_with(&format!(".agentCompany/work/{}/", work_id))
}
