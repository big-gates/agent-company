use std::{
    collections::{HashMap, HashSet},
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
    time::UNIX_EPOCH,
};

use tokio::{
    fs,
    process::Command,
    sync::{Mutex, broadcast, oneshot},
};

use crate::{
    application::ports::outbound::{RuntimeExecutionSettings, RuntimePaths, RuntimeUserAgent},
    domain::runtime::{
        entities::WorkTask,
        instruction_policy::{InstructionPolicyContext, build_agent_instruction},
        rag_context_policy::truncate_with_ellipsis,
    },
};

const RUNTIME_STDOUT_CAPTURE_FILE: &str = "_runtime-stream.log";
const FORBIDDEN_TEMPLATE_SOURCE_PREFIXES: [&str; 2] = ["knowledge-base/", "rag-agent-core/"];

#[allow(clippy::too_many_arguments)]
pub(super) async fn execute_auto_stage_command(
    push_tx: &broadcast::Sender<super::WsPushEvent>,
    execution_state: &Arc<Mutex<super::RuntimeExecutionState>>,
    paths: &RuntimePaths,
    workdir: &Path,
    active_task: &WorkTask,
    stage: &str,
    selected_agent: &RuntimeUserAgent,
    operating_mode: &str,
    policy_hash: &str,
    execution_settings: &RuntimeExecutionSettings,
    metrics_max_entries: usize,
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
    let estimated_input_tokens = super::reporting::estimate_input_tokens(&command_with_language);
    let prompt_chars = command_with_language.chars().count();
    let risk_level = super::normalize_task_risk(active_task);

    if let Err(error) = super::reporting::append_stage_input_token_metric(
        paths,
        &workdir_string,
        &active_task.work_id,
        stage,
        &selected_agent.id,
        &selected_agent.org_level,
        &provider_binary,
        operating_mode,
        &risk_level,
        policy_hash,
        estimated_input_tokens,
        prompt_chars,
        metrics_max_entries,
    )
    .await
    {
        super::push_agent_stream_message(
            push_tx,
            &workdir_string,
            &selected_agent.id,
            &request_id,
            "stderr",
            format!("stage input telemetry 기록 실패: {}", error),
        );
    }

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
    let pre_worktree_snapshot = {
        if let Some(paths) = read_git_changed_paths(&workdir_path).await {
            let fingerprints = read_git_changed_path_fingerprints(&workdir_path, &paths).await;
            Some((paths, fingerprints))
        } else {
            None
        }
    };
    let pre_output_artifact_snapshot = if stage == "WORK" && enforce_work_change {
        Some(read_work_output_artifact_fingerprints(&workdir_path, &active_task.work_id).await)
    } else {
        None
    };
    let pre_head_commit = if stage == "WORK" && enforce_work_change {
        read_git_head_commit(&workdir_path).await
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

    // CLI stdout을 UI 스트림과 함께 내부 런타임 캡처 파일에도 저장한다.
    // output.md는 에이전트 산출물 전용으로 두고, 스트림 캡처는 별도 파일로 분리한다.
    let stdout_capture_path = Some(work_output_dir.join(RUNTIME_STDOUT_CAPTURE_FILE));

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

    let provider_for_telemetry = provider_binary.clone();
    let outcome = super::command_execution::execute_agent_command(
        super::command_execution::ExecuteAgentCommandArgs {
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
            token_telemetry: Some(super::command_execution::CommandTokenTelemetry {
                paths: paths.clone(),
                workdir: workdir_string.clone(),
                work_id: active_task.work_id.clone(),
                stage: stage.trim().to_uppercase(),
                agent_id: selected_agent.id.clone(),
                org_level: selected_agent.org_level.clone(),
                provider: provider_for_telemetry,
                operating_mode: operating_mode.to_string(),
                risk_level,
                policy_hash: policy_hash.to_string(),
                estimated_input_tokens,
                prompt_chars,
                metrics_max_entries,
            }),
        },
    )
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

    if !outcome.is_success() {
        return outcome;
    }

    let post_worktree_paths = read_git_changed_paths(&workdir_path).await;
    if let (Some((before_paths, before_fingerprints)), Some(after_paths)) =
        (pre_worktree_snapshot.as_ref(), post_worktree_paths.as_ref())
    {
        let (new_source_paths, _, _) = classify_new_work_changes_with_fingerprints(
            &workdir_path,
            before_paths,
            after_paths,
            before_fingerprints,
            &active_task.work_id,
        )
        .await;
        let forbidden_template_paths = collect_forbidden_template_source_paths(&new_source_paths);
        if !forbidden_template_paths.is_empty() {
            let forbidden_summary = summarize_paths(&forbidden_template_paths, 8);
            super::push_agent_stream_message(
                push_tx,
                &workdir_string,
                &selected_agent.id,
                "work-change-verifier",
                "stderr",
                format!(
                    "자동 실행 결과 반려: 루트 템플릿 경로(knowledge-base/, rag-agent-core/)는 런타임 개발 대상이 아닙니다. 감지된 변경={}",
                    forbidden_summary
                ),
            );
            return super::CommandExecutionOutcome::failed(format!(
                "루트 템플릿 경로는 수정할 수 없습니다. outputDir 또는 .agentCompany/knowledge-base를 사용하세요. 감지된 변경={}",
                forbidden_summary
            ));
        }
    }

    if stage != "WORK" || !enforce_work_change {
        return outcome;
    }

    let output_artifact_changes =
        if let Some(before_output_artifact_snapshot) = pre_output_artifact_snapshot.as_ref() {
            let after_output_artifact_snapshot =
                read_work_output_artifact_fingerprints(&workdir_path, &active_task.work_id).await;
            classify_changed_paths_by_fingerprints(
                before_output_artifact_snapshot,
                &after_output_artifact_snapshot,
            )
        } else {
            Vec::new()
        };

    let Some((before_paths, before_fingerprints)) = pre_worktree_snapshot.as_ref() else {
        let artifact_summary = summarize_paths(&output_artifact_changes, 8);
        super::push_agent_stream_message(
            push_tx,
            &workdir_string,
            &selected_agent.id,
            "work-change-verifier",
            "stderr",
            format!(
                "WORK 결과 반려: 소스 변경 검증에 필요한 git 실행 전 상태를 읽지 못했습니다. output artifact changes={}",
                artifact_summary
            ),
        );
        return super::CommandExecutionOutcome::failed(
            "WORK는 프로젝트 소스 파일 변경이 필수지만 git 상태를 읽지 못해 검증에 실패했습니다."
                .to_string(),
        );
    };

    let Some(after_paths) = post_worktree_paths.as_ref() else {
        let artifact_summary = summarize_paths(&output_artifact_changes, 8);
        super::push_agent_stream_message(
            push_tx,
            &workdir_string,
            &selected_agent.id,
            "work-change-verifier",
            "stderr",
            format!(
                "WORK 결과 반려: 소스 변경 검증에 필요한 git 실행 후 상태를 읽지 못했습니다. output artifact changes={}",
                artifact_summary
            ),
        );
        return super::CommandExecutionOutcome::failed(
            "WORK는 프로젝트 소스 파일 변경이 필수지만 git 상태를 읽지 못해 검증에 실패했습니다."
                .to_string(),
        );
    };

    let (new_source_paths, new_artifact_paths, new_runtime_internal_paths) =
        classify_new_work_changes_with_fingerprints(
            &workdir_path,
            before_paths,
            after_paths,
            before_fingerprints,
            &active_task.work_id,
        )
        .await;
    let post_head_commit = read_git_head_commit(&workdir_path).await;
    let (committed_source_paths, committed_artifact_paths, committed_runtime_internal_paths) =
        classify_committed_work_changes(
            &workdir_path,
            pre_head_commit.as_deref(),
            post_head_commit.as_deref(),
            &active_task.work_id,
        )
        .await;
    let mut all_source_paths = new_source_paths.into_iter().collect::<HashSet<_>>();
    all_source_paths.extend(committed_source_paths);
    let mut all_source_paths = all_source_paths.into_iter().collect::<Vec<_>>();
    all_source_paths.sort();
    let mut all_artifact_paths = new_artifact_paths.into_iter().collect::<HashSet<_>>();
    all_artifact_paths.extend(committed_artifact_paths);
    all_artifact_paths.extend(output_artifact_changes);
    let mut all_artifact_paths = all_artifact_paths.into_iter().collect::<Vec<_>>();
    all_artifact_paths.sort();
    let mut all_runtime_internal_paths = new_runtime_internal_paths
        .into_iter()
        .collect::<HashSet<_>>();
    all_runtime_internal_paths.extend(committed_runtime_internal_paths);
    let mut all_runtime_internal_paths = all_runtime_internal_paths.into_iter().collect::<Vec<_>>();
    all_runtime_internal_paths.sort();

    if all_source_paths.is_empty() {
        let runtime_summary = summarize_paths(&all_runtime_internal_paths, 6);
        let artifact_summary = summarize_paths(&all_artifact_paths, 8);
        let committed_summary =
            summarize_head_range(pre_head_commit.as_deref(), post_head_commit.as_deref(), 12);
        super::push_agent_stream_message(
            push_tx,
            &workdir_string,
            &selected_agent.id,
            "work-change-verifier",
            "stderr",
            format!(
                "WORK 결과 반려: 프로젝트 소스 변경(.agentCompany/ 밖) 1개 이상이 필수입니다. \
	output artifact changes={}, 신규 내부 상태 변경={}, commit range={}",
                artifact_summary, runtime_summary, committed_summary
            ),
        );
        return super::CommandExecutionOutcome::failed(
            "유효한 WORK 소스 변경이 감지되지 않았습니다. 프로젝트 소스 파일 1개 이상을 수정하세요."
                .to_string(),
        );
    }

    let forbidden_template_paths = collect_forbidden_template_source_paths(&all_source_paths);
    if !forbidden_template_paths.is_empty() {
        let forbidden_summary = summarize_paths(&forbidden_template_paths, 8);
        super::push_agent_stream_message(
            push_tx,
            &workdir_string,
            &selected_agent.id,
            "work-change-verifier",
            "stderr",
            format!(
                "WORK 결과 반려: 루트 템플릿 경로(knowledge-base/, rag-agent-core/)는 런타임 개발 대상이 아닙니다. 감지된 변경={}",
                forbidden_summary
            ),
        );
        return super::CommandExecutionOutcome::failed(format!(
            "루트 템플릿 경로는 수정할 수 없습니다. outputDir 또는 .agentCompany/knowledge-base를 사용하세요. 감지된 변경={}",
            forbidden_summary
        ));
    }

    super::push_agent_stream_message(
        push_tx,
        &workdir_string,
        &selected_agent.id,
        "work-change-verifier",
        "system",
        format!(
            "WORK 소스 변경 확인: {}",
            summarize_paths(&all_source_paths, 8)
        ),
    );

    outcome
}

pub(super) async fn read_work_output_artifact_fingerprints(
    workdir: &Path,
    work_id: &str,
) -> HashMap<String, u64> {
    let mut fingerprints = HashMap::new();
    let root = workdir.join(".agentCompany").join("work").join(work_id);
    let mut pending = vec![root];

    while let Some(directory) = pending.pop() {
        let mut entries = match fs::read_dir(&directory).await {
            Ok(entries) => entries,
            Err(_) => continue,
        };

        while let Ok(Some(entry)) = entries.next_entry().await {
            let entry_path = entry.path();
            let metadata = match entry.metadata().await {
                Ok(metadata) => metadata,
                Err(_) => continue,
            };

            if metadata.is_dir() {
                pending.push(entry_path);
                continue;
            }

            if !metadata.is_file() {
                continue;
            }

            if entry_path
                .file_name()
                .is_some_and(|name| name == RUNTIME_STDOUT_CAPTURE_FILE)
            {
                continue;
            }

            let Ok(relative_path) = entry_path.strip_prefix(workdir) else {
                continue;
            };
            let relative_path = relative_path.to_string_lossy().replace('\\', "/");
            let fingerprint = compute_path_fingerprint(workdir, &relative_path).await;
            fingerprints.insert(relative_path, fingerprint);
        }
    }

    fingerprints
}

pub(super) fn classify_changed_paths_by_fingerprints(
    before: &HashMap<String, u64>,
    after: &HashMap<String, u64>,
) -> Vec<String> {
    let mut changed_paths = HashSet::new();

    for (path, after_fingerprint) in after {
        match before.get(path) {
            Some(before_fingerprint) if before_fingerprint == after_fingerprint => {}
            _ => {
                changed_paths.insert(path.clone());
            }
        }
    }

    for path in before.keys() {
        if !after.contains_key(path) {
            changed_paths.insert(path.clone());
        }
    }

    let mut changed_paths = changed_paths.into_iter().collect::<Vec<_>>();
    changed_paths.sort();
    changed_paths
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

pub(super) async fn read_git_head_commit(workdir: &Path) -> Option<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(workdir)
        .arg("rev-parse")
        .arg("HEAD")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .await
        .ok()?;
    if !output.status.success() {
        return None;
    }

    let head = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if head.is_empty() { None } else { Some(head) }
}

pub(super) async fn classify_committed_work_changes(
    workdir: &Path,
    before_head: Option<&str>,
    after_head: Option<&str>,
    work_id: &str,
) -> (Vec<String>, Vec<String>, Vec<String>) {
    let Some(before_head) = before_head.map(str::trim).filter(|value| !value.is_empty()) else {
        return (Vec::new(), Vec::new(), Vec::new());
    };
    let Some(after_head) = after_head.map(str::trim).filter(|value| !value.is_empty()) else {
        return (Vec::new(), Vec::new(), Vec::new());
    };
    if before_head == after_head {
        return (Vec::new(), Vec::new(), Vec::new());
    }

    let output = Command::new("git")
        .arg("-C")
        .arg(workdir)
        .arg("diff")
        .arg("--name-only")
        .arg("--find-renames")
        .arg("--diff-filter=ACDMRTUXB")
        .arg(before_head)
        .arg(after_head)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .await;

    let Ok(output) = output else {
        return (Vec::new(), Vec::new(), Vec::new());
    };
    if !output.status.success() {
        return (Vec::new(), Vec::new(), Vec::new());
    }

    let raw = String::from_utf8_lossy(&output.stdout);
    let mut source_paths = HashSet::new();
    let mut artifact_paths = HashSet::new();
    let mut runtime_internal_paths = HashSet::new();
    for raw_line in raw.lines() {
        let path = raw_line.trim();
        if path.is_empty() {
            continue;
        }
        classify_work_change_path(
            path,
            work_id,
            &mut source_paths,
            &mut artifact_paths,
            &mut runtime_internal_paths,
        );
    }

    finalize_classified_paths(source_paths, artifact_paths, runtime_internal_paths)
}

fn summarize_head_range(
    before_head: Option<&str>,
    after_head: Option<&str>,
    short_len: usize,
) -> String {
    let Some(before_head) = before_head.map(str::trim).filter(|value| !value.is_empty()) else {
        return "-".to_string();
    };
    let Some(after_head) = after_head.map(str::trim).filter(|value| !value.is_empty()) else {
        return "-".to_string();
    };
    if before_head == after_head {
        return "unchanged".to_string();
    }

    let short = |value: &str| value.chars().take(short_len.max(4)).collect::<String>();
    format!("{}..{}", short(before_head), short(after_head))
}

pub(super) async fn read_git_changed_path_fingerprints(
    workdir: &Path,
    paths: &HashSet<String>,
) -> HashMap<String, u64> {
    let mut fingerprints = HashMap::with_capacity(paths.len());
    for path in paths {
        let fingerprint = compute_path_fingerprint(workdir, path).await;
        fingerprints.insert(path.clone(), fingerprint);
    }
    fingerprints
}

pub(super) fn classify_new_work_changes(
    before: &HashSet<String>,
    after: &HashSet<String>,
    work_id: &str,
) -> (Vec<String>, Vec<String>, Vec<String>) {
    let mut source_paths = HashSet::new();
    let mut artifact_paths = HashSet::new();
    let mut runtime_internal_paths = HashSet::new();

    for path in after.difference(before) {
        classify_work_change_path(
            path,
            work_id,
            &mut source_paths,
            &mut artifact_paths,
            &mut runtime_internal_paths,
        );
    }

    finalize_classified_paths(source_paths, artifact_paths, runtime_internal_paths)
}

pub(super) async fn classify_new_work_changes_with_fingerprints(
    workdir: &Path,
    before: &HashSet<String>,
    after: &HashSet<String>,
    before_fingerprints: &HashMap<String, u64>,
    work_id: &str,
) -> (Vec<String>, Vec<String>, Vec<String>) {
    let (base_source_paths, base_artifact_paths, base_runtime_internal_paths) =
        classify_new_work_changes(before, after, work_id);

    let mut source_paths = base_source_paths.into_iter().collect::<HashSet<_>>();
    let mut artifact_paths = base_artifact_paths.into_iter().collect::<HashSet<_>>();
    let mut runtime_internal_paths = base_runtime_internal_paths
        .into_iter()
        .collect::<HashSet<_>>();

    for path in before.intersection(after) {
        let before_fingerprint = before_fingerprints.get(path).copied().unwrap_or_default();
        let after_fingerprint = compute_path_fingerprint(workdir, path).await;
        if before_fingerprint == after_fingerprint {
            continue;
        }

        classify_work_change_path(
            path,
            work_id,
            &mut source_paths,
            &mut artifact_paths,
            &mut runtime_internal_paths,
        );
    }

    finalize_classified_paths(source_paths, artifact_paths, runtime_internal_paths)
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

pub(super) fn collect_forbidden_template_source_paths(paths: &[String]) -> Vec<String> {
    let mut forbidden_paths = paths
        .iter()
        .filter(|path| is_forbidden_template_source_path(path))
        .cloned()
        .collect::<Vec<_>>();
    forbidden_paths.sort();
    forbidden_paths.dedup();
    forbidden_paths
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

fn classify_work_change_path(
    path: &str,
    work_id: &str,
    source_paths: &mut HashSet<String>,
    artifact_paths: &mut HashSet<String>,
    runtime_internal_paths: &mut HashSet<String>,
) {
    if is_runtime_internal_mutation_path(path) {
        runtime_internal_paths.insert(path.to_string());
        return;
    }

    if is_runtime_internal_output_capture_path(path, work_id) {
        runtime_internal_paths.insert(path.to_string());
        return;
    }

    if is_work_output_artifact_path(path, work_id) {
        artifact_paths.insert(path.to_string());
        return;
    }

    if path.starts_with(".agentCompany/") {
        return;
    }

    source_paths.insert(path.to_string());
}

fn finalize_classified_paths(
    source_paths: HashSet<String>,
    artifact_paths: HashSet<String>,
    runtime_internal_paths: HashSet<String>,
) -> (Vec<String>, Vec<String>, Vec<String>) {
    let mut source_paths = source_paths.into_iter().collect::<Vec<_>>();
    let mut artifact_paths = artifact_paths.into_iter().collect::<Vec<_>>();
    let mut runtime_internal_paths = runtime_internal_paths.into_iter().collect::<Vec<_>>();

    source_paths.sort();
    artifact_paths.sort();
    runtime_internal_paths.sort();

    (source_paths, artifact_paths, runtime_internal_paths)
}

async fn compute_path_fingerprint(workdir: &Path, relative_path: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    relative_path.hash(&mut hasher);

    let full_path = workdir.join(relative_path);
    match fs::read(&full_path).await {
        Ok(content) => {
            "file".hash(&mut hasher);
            content.hash(&mut hasher);
            hasher.finish()
        }
        Err(_) => match fs::symlink_metadata(&full_path).await {
            Ok(metadata) => {
                "meta".hash(&mut hasher);
                metadata.len().hash(&mut hasher);
                metadata.file_type().is_dir().hash(&mut hasher);
                metadata.file_type().is_symlink().hash(&mut hasher);
                let modified = metadata
                    .modified()
                    .ok()
                    .and_then(|value| value.duration_since(UNIX_EPOCH).ok())
                    .map(|value| value.as_nanos())
                    .unwrap_or_default();
                modified.hash(&mut hasher);
                hasher.finish()
            }
            Err(_) => {
                "missing".hash(&mut hasher);
                hasher.finish()
            }
        },
    }
}

fn is_runtime_internal_mutation_path(path: &str) -> bool {
    path.starts_with(".agentCompany/state/")
        || path.starts_with(".agentCompany/logs/")
        || path.starts_with(".agentCompany/tasks/")
}

fn is_work_output_artifact_path(path: &str, work_id: &str) -> bool {
    path.starts_with(&format!(".agentCompany/work/{}/", work_id))
}

fn is_runtime_internal_output_capture_path(path: &str, work_id: &str) -> bool {
    path.starts_with(&format!(".agentCompany/work/{}/", work_id))
        && path.ends_with(&format!("/{}", RUNTIME_STDOUT_CAPTURE_FILE))
}

fn is_forbidden_template_source_path(path: &str) -> bool {
    FORBIDDEN_TEMPLATE_SOURCE_PREFIXES.iter().any(|prefix| {
        if let Some(root) = prefix.strip_suffix('/') {
            path == root || path.starts_with(prefix)
        } else {
            path == *prefix || path.starts_with(prefix)
        }
    })
}

#[cfg(test)]
mod tests {
    use super::{classify_changed_paths_by_fingerprints, collect_forbidden_template_source_paths};
    use std::collections::HashMap;

    #[test]
    fn classify_changed_paths_by_fingerprints_detects_added_modified_and_removed() {
        let before = HashMap::from([
            ("a.txt".to_string(), 1_u64),
            ("b.txt".to_string(), 2_u64),
            ("c.txt".to_string(), 3_u64),
        ]);
        let after = HashMap::from([
            ("b.txt".to_string(), 5_u64),
            ("c.txt".to_string(), 3_u64),
            ("d.txt".to_string(), 7_u64),
        ]);

        let changed = classify_changed_paths_by_fingerprints(&before, &after);
        assert_eq!(
            changed,
            vec![
                "a.txt".to_string(),
                "b.txt".to_string(),
                "d.txt".to_string()
            ]
        );
    }

    #[test]
    fn classify_changed_paths_by_fingerprints_returns_empty_when_identical() {
        let before = HashMap::from([("x.log".to_string(), 10_u64), ("y.log".to_string(), 11_u64)]);
        let after = HashMap::from([("x.log".to_string(), 10_u64), ("y.log".to_string(), 11_u64)]);

        let changed = classify_changed_paths_by_fingerprints(&before, &after);
        assert!(changed.is_empty());
    }

    #[test]
    fn collect_forbidden_template_source_paths_detects_root_templates_only() {
        let paths = vec![
            "src/main.rs".to_string(),
            ".agentCompany/knowledge-base/history/plans/a.md".to_string(),
            "knowledge-base".to_string(),
            "knowledge-base/history/plans/work-a.md".to_string(),
            "rag-agent-core/context-model/query-patterns.md".to_string(),
            "knowledge-base/technical/ops.md".to_string(),
        ];

        let forbidden = collect_forbidden_template_source_paths(&paths);
        assert_eq!(
            forbidden,
            vec![
                "knowledge-base".to_string(),
                "knowledge-base/history/plans/work-a.md".to_string(),
                "knowledge-base/technical/ops.md".to_string(),
                "rag-agent-core/context-model/query-patterns.md".to_string()
            ]
        );
    }
}
