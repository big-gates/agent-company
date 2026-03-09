use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use chrono::Utc;
use futures::future::join_all;
use serde_json::json;
use tokio::{
    sync::{Mutex, Notify, RwLock, broadcast, oneshot},
};
use tracing::{error, info, warn};

use super::*;

pub(super) fn runtime_workdir_key(workdir: &Path) -> String {
    workdir.to_string_lossy().to_string()
}

/// Standalone helper: check if auto-compose is needed after project analysis,
/// and if so, persist the new team to agents.json and broadcast the change.
pub(super) async fn run_auto_compose_if_needed(
    workdir: &Path,
    ctx: &project_analyzer::ProjectContext,
    repository: &dyn RuntimeRepository,
    push_tx: &broadcast::Sender<WsPushEvent>,
) {
    let workdir_key = runtime_workdir_key(workdir);

    // Read current agents for this workdir
    let current_agents = match repository.read_user_agents().await {
        Ok(settings) => settings
            .workdirs
            .get(&workdir_key)
            .cloned()
            .unwrap_or_default(),
        Err(e) => {
            warn!("auto-compose: cannot read agents: {e}");
            return;
        }
    };

    let new_agents = match team_templates::maybe_auto_compose(workdir, ctx, &current_agents).await
    {
        Some(agents) => agents,
        None => return, // composition not needed
    };

    // Persist
    let mut settings = match repository.read_user_agents().await {
        Ok(s) => s,
        Err(e) => {
            warn!("auto-compose: cannot read agents for persist: {e}");
            return;
        }
    };

    let bucket = settings
        .workdirs
        .entry(workdir_key.clone())
        .or_default();
    bucket.clear();
    let created_count = new_agents.len();
    bucket.extend(new_agents);

    if let Err(e) = validate_agent_topology(bucket) {
        warn!("auto-compose: topology validation failed: {e}");
        return;
    }

    let all_agents = bucket.clone();
    if let Err(e) = repository.write_user_agents(&settings).await {
        warn!("auto-compose: failed to write agents: {e}");
        return;
    }

    // Sync KB docs
    let paths = repository.resolve_paths(workdir.to_path_buf());
    for agent in &all_agents {
        let _ = sync_agent_knowledge_docs(&paths, agent).await;
    }

    // Broadcast org chart update via a log event
    let envelope = build_envelope(
        "runtime:auto_compose",
        serde_json::json!({
            "workdir": workdir_key,
            "agents_created": created_count,
        }),
    );
    if let Ok(payload) = serde_json::to_value(envelope) {
        let _ = push_tx.send(WsPushEvent {
            workdir: Some(workdir_key.clone()),
            payload,
        });
    }

    info!(
        "auto-compose deployed {} agents for workdir={}",
        created_count, workdir_key,
    );
}

pub(super) fn empty_runtime_snapshot() -> RuntimeSnapshot {
    RuntimeSnapshot {
        workdir: None,
        initialized: false,
        is_running: false,
        runtime_state: None,
        live_state: None,
        events: vec![],
        stdout: vec![],
        stderr: vec![],
        tasks: vec![],
    }
}

pub(super) struct RuntimeLoopArgs {
    pub(super) repository: Arc<dyn RuntimeRepository>,
    pub(super) llm: Arc<dyn LlmPort>,
    pub(super) push_tx: broadcast::Sender<WsPushEvent>,
    pub(super) execution_state: Arc<Mutex<RuntimeExecutionState>>,
    pub(super) paths: RuntimePaths,
    pub(super) workdir: PathBuf,
    pub(super) logs: Arc<RwLock<LogBuffers>>,
    pub(super) config: RuntimeConfig,
    pub(super) guideline_content: String,
    pub(super) tasks: Vec<WorkTask>,
    pub(super) stop_rx: oneshot::Receiver<String>,
    pub(super) loop_wakeup: Arc<Notify>,
}

pub(super) async fn run_runtime_loop(args: RuntimeLoopArgs) {
    let mut tasks = args.tasks;

    let mut runtime_state = RuntimeStateFile {
        status: "running".to_string(),
        updated_at: Utc::now().to_rfc3339(),
        active_workdir: args.workdir.to_string_lossy().to_string(),
        started_at: Some(Utc::now().to_rfc3339()),
        guideline_path: Some(
            runtime_guideline_path_for_paths(&args.paths)
                .to_string_lossy()
                .to_string(),
        ),
        processed_events: Some(0),
        pid: Some(std::process::id()),
        stage_message_generation_enabled: Some(args.llm.is_enabled()),
        stage_message_model: Some(args.llm.model_name()),
        role_prompt_version: Some(ROLE_PROMPT_VERSION.to_string()),
        stopped_at: None,
        reason: None,
    };

    let mut task_index = 0usize;
    let mut stage_index = 0usize;
    let mut recent_events: Vec<RuntimeEvent> = Vec::new();
    let mut last_blocked_transition: Option<String> = None;
    let mut last_policy_hash: Option<String> = None;
    let mut policy_reapproval_work_id: Option<String> = None;
    let mut rag_context_cache = HashMap::<String, String>::new();
    let mut pending_worktree_sessions =
        HashMap::<String, RuntimeWorktreeSession>::new();
    let mut stop_rx = args.stop_rx;
    // 프로젝트 컨텍스트 주기 분석: 루프 시작 시 즉시 분석된 것으로 간주 (init 시 이미 실행됨)
    let mut last_project_context_at = std::time::Instant::now();

    push_stdout(
        &args.logs,
        format!(
            "[agent-company] workdir: {}",
            args.workdir.to_string_lossy()
        ),
    )
    .await;
    push_stdout(
        &args.logs,
        format!(
            "[agent-company] guideline: {}",
            runtime_guideline_path_for_paths(&args.paths).to_string_lossy()
        ),
    )
    .await;
    push_stdout(
        &args.logs,
        format!(
            "[agent-company] mode: {}",
            if STAGES.iter().any(|stage| should_auto_execute_stage(stage)) {
                if args.llm.is_enabled() {
                    format!("llm:{}+auto-cli", args.llm.model_name())
                } else {
                    "auto-cli".to_string()
                }
            } else if args.llm.is_enabled() {
                format!("llm:{}", args.llm.model_name())
            } else {
                "simulation".to_string()
            }
        ),
    )
    .await;
    push_stdout(
        &args.logs,
        "[agent-company] 실시간 에이전트 루프 시작 (종료: Ctrl+C)".to_string(),
    )
    .await;

    let workdir_string = args.workdir.to_string_lossy().to_string();

    // 루프 시작 전 복구: 완료(done) 태스크 중 사이클 요약본이 없는 것을 즉시 생성한다.
    // 서버 재시작으로 CYCLE_END 처리가 누락된 경우를 대비한 1회성 복구다.
    {
        let summaries_dir = args
            .workdir
            .join(".agentCompany")
            .join("knowledge-base")
            .join("history")
            .join("summaries");
        // 복구 대상 태스크를 먼저 수집한다 (borrow 충돌 방지).
        let recovery_targets: Vec<(String, String)> = tasks
            .iter()
            .filter(|t| is_done_task_status(&t.status))
            .filter(|t| {
                let suffix = format!("-{}-summary.md", t.work_id);
                // summaries_dir 의 파일 목록을 동기 방식으로 확인한다.
                // async 컨텍스트이지만 blocking 없이 std::fs 를 사용해 간소화한다.
                match std::fs::read_dir(&summaries_dir) {
                    Ok(entries) => !entries
                        .filter_map(|e| e.ok())
                        .any(|e| e.file_name().to_string_lossy().ends_with(&suffix)),
                    Err(_) => true, // summaries_dir 없으면 요약 없음
                }
            })
            .map(|t| (t.work_id.clone(), t.title.clone()))
            .collect();

        for (recovery_work_id, recovery_title) in &recovery_targets {
            let msg = format!(
                "[cycle-summary-recovery] {} 요약본 누락 감지, 복구 시작",
                recovery_work_id
            );
            push_log_message(&args.push_tx, &workdir_string, "stdout", &msg);
            push_stdout(&args.logs, msg).await;
            generate_cycle_summary(CycleSummaryArgs {
                workdir: args.workdir.clone(),
                work_id: recovery_work_id.clone(),
                task_title: recovery_title.clone(),
                rag_engine_root: args.config.rag_engine_root.clone(),
                push_tx: args.push_tx.clone(),
                workdir_string: workdir_string.clone(),
                logs: args.logs.clone(),
                company_dir: args.paths.company_dir.clone(),
            })
            .await;
        }
    }

    loop {
        tokio::select! {
            reason = &mut stop_rx => {
                let reason = reason.unwrap_or_else(|_| "STOP".to_string());
                runtime_state.status = "stopped".to_string();
                runtime_state.updated_at = Utc::now().to_rfc3339();
                runtime_state.stopped_at = Some(Utc::now().to_rfc3339());
                runtime_state.reason = Some(reason.clone());

                if let Err(err) = args.repository.write_runtime_state(&args.paths, &runtime_state).await {
                    error!("failed to write stop runtime state: {}", err);
                }

                push_stdout(&args.logs, format!("[agent-company] 종료: {}", reason)).await;
                push_snapshot(&args.push_tx, &workdir_string, &args.repository, &args.paths, &args.logs, false).await;
                break;
            }
            _ = async {
                // sleep 이 만료되거나 외부에서 notify_one() 이 호출되면 즉시 깨어난다.
                let _ = tokio::time::timeout(
                    Duration::from_millis(args.config.loop_interval_ms),
                    args.loop_wakeup.notified(),
                )
                .await;
            } => {
                // Phase 57: 루프 일시정지 체크 — paused_workdirs에 포함된 경우 이번 iteration 스킵
                {
                    let state = args.execution_state.lock().await;
                    if state.paused_workdirs.contains(&workdir_string) {
                        drop(state);
                        tokio::time::sleep(Duration::from_millis(500)).await;
                        continue;
                    }
                }

                // 프로젝트 컨텍스트 주기 재분석 + 자동 팀 구성
                let refresh_interval = args.config.project_context_refresh_interval_sec;
                if refresh_interval > 0
                    && last_project_context_at.elapsed().as_secs() >= refresh_interval
                {
                    last_project_context_at = std::time::Instant::now();
                    let ctx_workdir = args.workdir.clone();
                    let repo_clone = args.repository.clone();
                    let push_clone = args.push_tx.clone();
                    tokio::spawn(async move {
                        let ctx = project_analyzer::analyze_project(&ctx_workdir).await;
                        match project_analyzer::save_project_context(&ctx_workdir, &ctx).await {
                            Ok(_) => {
                                info!(
                                    "project context refreshed: root={}, languages=[{}]",
                                    ctx.project_root,
                                    ctx.languages.join(", ")
                                );
                            }
                            Err(e) => {
                                warn!("project context refresh save failed: {e}");
                                return;
                            }
                        }
                        // Auto-compose team if stack changed
                        run_auto_compose_if_needed(&ctx_workdir, &ctx, &*repo_clone, &push_clone)
                            .await;
                    });
                }

                let now = Utc::now().to_rfc3339();
                let (operating_mode, policy_hash) = match read_runtime_policy_context(&args.paths).await
                {
                    Ok(value) => {
                        if last_blocked_transition.as_deref() == Some("SYSTEM::POLICY_CONTEXT") {
                            last_blocked_transition = None;
                        }
                        value
                    }
                    Err(err) => {
                        let blocked_key = "SYSTEM::POLICY_CONTEXT";
                        let error_line = format!("policy context read error: {}", err);
                        push_stderr(&args.logs, error_line.clone()).await;
                        push_log_message(&args.push_tx, &workdir_string, "stderr", &error_line);

                        if last_blocked_transition.as_deref() != Some(blocked_key) {
                            let fallback_mode = read_operating_mode_from_config(&args.paths)
                                .await
                                .unwrap_or_else(|_| OPERATING_MODE_ADAPTIVE.to_string());
                            let blocked_event = RuntimeEvent {
                                timestamp: now.clone(),
                                level: "warning".to_string(),
                                stage: "BLOCKED".to_string(),
                                agent: "policy-gate".to_string(),
                                workdir: workdir_string.clone(),
                                work_id: "-".to_string(),
                                operating_mode: fallback_mode.clone(),
                                risk_level: RISK_LEVEL_HIGH.to_string(),
                                policy_hash: "invalid".to_string(),
                                title: None,
                                message: format!("policy context unavailable: {}", err),
                                source: Some("policy-context".to_string()),
                            };

                            if let Some(processed) = runtime_state.processed_events.as_mut() {
                                *processed += 1;
                            }
                            runtime_state.updated_at = now.clone();

                            recent_events.insert(0, blocked_event.clone());
                            recent_events.truncate(20);

                            let live_state = LiveStateFile {
                                active_task: None,
                                last_event: Some(blocked_event.clone()),
                                recent_events: recent_events.clone(),
                            };

                            let _ = args.repository.append_event(&args.paths, &blocked_event).await;
                            let _ = args
                                .repository
                                .write_runtime_state(&args.paths, &runtime_state)
                                .await;
                            let _ = args.repository.write_live_state(&args.paths, &live_state).await;
                            let _ = append_metrics_event(
                                &args.paths,
                                json!({
                                    "eventType": "policy.blocked",
                                    "timestamp": blocked_event.timestamp,
                                    "workdir": blocked_event.workdir,
                                    "workId": blocked_event.work_id,
                                    "operatingMode": blocked_event.operating_mode,
                                    "riskLevel": blocked_event.risk_level,
                                    "policyHash": blocked_event.policy_hash,
                                    "reason": blocked_event.message,
                                }),
                                args.config.metrics_max_entries,
                            )
                            .await;

                            let log_line = format!(
                                "[{}] [{}] {}",
                                blocked_event.timestamp, blocked_event.agent, blocked_event.message
                            );
                            push_stdout(&args.logs, log_line.clone()).await;
                            push_log_message(&args.push_tx, &workdir_string, "stdout", &log_line);
                            push_snapshot(
                                &args.push_tx,
                                &workdir_string,
                                &args.repository,
                                &args.paths,
                                &args.logs,
                                true,
                            )
                            .await;
                        }

                        last_blocked_transition = Some(blocked_key.to_string());
                        continue;
                    }
                };
                if let Some(previous_policy_hash) = last_policy_hash.clone()
                    && previous_policy_hash != policy_hash
                {
                    let tracked_work_id = tasks
                        .get(task_index)
                        .map(|task| task.work_id.clone())
                        .or_else(|| tasks.first().map(|task| task.work_id.clone()));
                    let tracked_work_id = tracked_work_id.unwrap_or_else(|| "-".to_string());
                    policy_reapproval_work_id = Some(tracked_work_id.clone());
                    last_blocked_transition = None;
                    if let Err(err) = append_metrics_event(
                        &args.paths,
                        json!({
                            "eventType": "policy.changed",
                            "timestamp": now.clone(),
                            "workdir": workdir_string.clone(),
                            "workId": tracked_work_id,
                            "operatingMode": operating_mode.clone(),
                            "previousPolicyHash": previous_policy_hash,
                            "policyHash": policy_hash.clone(),
                            "requiresReapproval": true,
                        }),
                        args.config.metrics_max_entries,
                    )
                    .await
                    {
                        error!("failed to append policy.changed metric event: {}", err);
                    }
                }
                last_policy_hash = Some(policy_hash.clone());
                let approval_rules = match load_approval_rules(&args.paths, &operating_mode).await {
                    Ok(value) => {
                        if last_blocked_transition.as_deref() == Some("SYSTEM::APPROVAL_RULES") {
                            last_blocked_transition = None;
                        }
                        value
                    }
                    Err(err) => {
                        let blocked_key = "SYSTEM::APPROVAL_RULES";
                        let error_line = format!("approval rules read error: {}", err);
                        push_stderr(&args.logs, error_line.clone()).await;
                        push_log_message(&args.push_tx, &workdir_string, "stderr", &error_line);

                        if last_blocked_transition.as_deref() != Some(blocked_key) {
                            let blocked_event = RuntimeEvent {
                                timestamp: now.clone(),
                                level: "warning".to_string(),
                                stage: "BLOCKED".to_string(),
                                agent: "policy-gate".to_string(),
                                workdir: workdir_string.clone(),
                                work_id: "-".to_string(),
                                operating_mode: operating_mode.clone(),
                                risk_level: RISK_LEVEL_HIGH.to_string(),
                                policy_hash: policy_hash.clone(),
                                title: None,
                                message: format!("approval matrix unavailable: {}", err),
                                source: Some("approval-matrix".to_string()),
                            };

                            if let Some(processed) = runtime_state.processed_events.as_mut() {
                                *processed += 1;
                            }
                            runtime_state.updated_at = now.clone();

                            recent_events.insert(0, blocked_event.clone());
                            recent_events.truncate(20);

                            let live_state = LiveStateFile {
                                active_task: None,
                                last_event: Some(blocked_event.clone()),
                                recent_events: recent_events.clone(),
                            };

                            let _ = args.repository.append_event(&args.paths, &blocked_event).await;
                            let _ = args
                                .repository
                                .write_runtime_state(&args.paths, &runtime_state)
                                .await;
                            let _ = args.repository.write_live_state(&args.paths, &live_state).await;
                            let _ = append_metrics_event(
                                &args.paths,
                                json!({
                                    "eventType": "policy.blocked",
                                    "timestamp": blocked_event.timestamp,
                                    "workdir": blocked_event.workdir,
                                    "workId": blocked_event.work_id,
                                    "operatingMode": blocked_event.operating_mode,
                                    "riskLevel": blocked_event.risk_level,
                                    "policyHash": blocked_event.policy_hash,
                                    "reason": blocked_event.message,
                                    "blockedType": "approval-matrix",
                                }),
                                args.config.metrics_max_entries,
                            )
                            .await;

                            let log_line = format!(
                                "[{}] [{}] {}",
                                blocked_event.timestamp, blocked_event.agent, blocked_event.message
                            );
                            push_stdout(&args.logs, log_line.clone()).await;
                            push_log_message(&args.push_tx, &workdir_string, "stdout", &log_line);
                            push_snapshot(
                                &args.push_tx,
                                &workdir_string,
                                &args.repository,
                                &args.paths,
                                &args.logs,
                                true,
                            )
                            .await;
                        }
                        last_blocked_transition = Some(blocked_key.to_string());
                        continue;
                    }
                };

                if let Ok(latest_tasks) = args.repository.read_tasks(&args.paths).await {
                    tasks = latest_tasks;
                    if task_index >= tasks.len() {
                        task_index = find_next_runnable_task_index(&tasks, 0).unwrap_or(tasks.len());
                        stage_index = 0;
                    } else if stage_index == 0
                        && tasks
                            .get(task_index)
                            .is_some_and(|task| is_done_task_status(&task.status))
                    {
                        task_index = find_next_runnable_task_index(&tasks, task_index + 1)
                            .unwrap_or(tasks.len());
                    }
                }

                let Some(active_task) = tasks.get_mut(task_index) else {
                    let idle_event = RuntimeEvent {
                        timestamp: now.clone(),
                        level: "info".to_string(),
                        stage: "IDLE".to_string(),
                        agent: "chief-integration".to_string(),
                        workdir: workdir_string.clone(),
                        work_id: "-".to_string(),
                        operating_mode: operating_mode.clone(),
                        risk_level: RISK_LEVEL_UNKNOWN.to_string(),
                        policy_hash: policy_hash.clone(),
                        title: None,
                        message: "처리할 작업이 없어 대기 중입니다.".to_string(),
                        source: None,
                    };

                    if let Some(processed) = runtime_state.processed_events.as_mut() {
                        *processed += 1;
                    }
                    runtime_state.updated_at = now.clone();

                    recent_events.insert(0, idle_event.clone());
                    recent_events.truncate(20);

                    let live = LiveStateFile {
                        active_task: None,
                        last_event: Some(idle_event.clone()),
                        recent_events: recent_events.clone(),
                    };

                    let _ = args.repository.append_event(&args.paths, &idle_event).await;
                    let _ = args.repository.write_runtime_state(&args.paths, &runtime_state).await;
                    let _ = args.repository.write_live_state(&args.paths, &live).await;

                    push_stdout(
                        &args.logs,
                        format!("[{}] [{}] {}", idle_event.timestamp, idle_event.agent, idle_event.message),
                    )
                    .await;
                    push_log_message(&args.push_tx, &workdir_string, "stdout", &format!("[{}] [{}] {}", idle_event.timestamp, idle_event.agent, idle_event.message));
                    push_snapshot(&args.push_tx, &workdir_string, &args.repository, &args.paths, &args.logs, true).await;
                    continue;
                };

                // --- Determine execution mode for this task ---
                let exec_mode: ExecutionMode = active_task
                    .execution_mode
                    .as_deref()
                    .and_then(ExecutionMode::from_str_opt)
                    .unwrap_or_else(|| {
                        let score =
                            organization_routing::compute_task_complexity_score(active_task);
                        let mode = determine_execution_mode(score);
                        active_task.execution_mode = Some(mode.as_str().to_string());
                        mode
                    });
                let mode_stages = stages_for_mode(exec_mode);

                if stage_index == 0
                    && let Ok(stage_from_status) =
                        normalize_runtime_stage_from_status(active_task.status.as_str())
                    && let Some(mapped_stage_index) =
                        mode_stages.iter().position(|candidate| *candidate == stage_from_status)
                {
                    stage_index = mapped_stage_index;
                }

                if let Some(reapproval_work_id) = policy_reapproval_work_id.clone() {
                    let transition_key = build_transition_key("PLAN", "WORK");
                    let reapproval_key =
                        format!("{}::{}::POLICY_REAPPROVAL", reapproval_work_id, transition_key);
                    let approved = match has_approved_transition(
                        &args.paths,
                        &reapproval_work_id,
                        &operating_mode,
                        "PLAN",
                        "WORK",
                        &policy_hash,
                    )
                    .await
                    {
                        Ok(value) => value,
                        Err(err) => {
                            let error_line = format!(
                                "policy reapproval check error ({}): {}",
                                transition_key, err
                            );
                            push_stderr(&args.logs, error_line.clone()).await;
                            push_log_message(&args.push_tx, &workdir_string, "stderr", &error_line);
                            continue;
                        }
                    };
                    if !approved {
                        if last_blocked_transition.as_deref() != Some(reapproval_key.as_str()) {
                            let blocked_event = RuntimeEvent {
                                timestamp: now.clone(),
                                level: "warning".to_string(),
                                stage: "BLOCKED".to_string(),
                                agent: "policy-gate".to_string(),
                                workdir: workdir_string.clone(),
                                work_id: reapproval_work_id.clone(),
                                operating_mode: operating_mode.clone(),
                                risk_level: RISK_LEVEL_HIGH.to_string(),
                                policy_hash: policy_hash.clone(),
                                title: Some(active_task.title.clone()),
                                message: format!(
                                    "policy hash changed. transition {} must be re-approved before continuing.",
                                    transition_key
                                ),
                                source: Some("policy-reapproval".to_string()),
                            };

                            if let Some(processed) = runtime_state.processed_events.as_mut() {
                                *processed += 1;
                            }
                            runtime_state.updated_at = now.clone();

                            recent_events.insert(0, blocked_event.clone());
                            recent_events.truncate(20);

                            let live_state = LiveStateFile {
                                active_task: Some(active_task.clone()),
                                last_event: Some(blocked_event.clone()),
                                recent_events: recent_events.clone(),
                            };

                            let _ = args.repository.append_event(&args.paths, &blocked_event).await;
                            let _ = args
                                .repository
                                .write_runtime_state(&args.paths, &runtime_state)
                                .await;
                            let _ = args.repository.write_live_state(&args.paths, &live_state).await;
                            let _ = append_metrics_event(
                                &args.paths,
                                json!({
                                    "eventType": "approval.blocked",
                                    "timestamp": blocked_event.timestamp,
                                    "workdir": blocked_event.workdir,
                                    "workId": blocked_event.work_id,
                                    "operatingMode": blocked_event.operating_mode,
                                    "riskLevel": blocked_event.risk_level,
                                    "policyHash": blocked_event.policy_hash,
                                    "transitionKey": transition_key,
                                    "fromStage": "PLAN",
                                    "toStage": "WORK",
                                    "blockedType": "policy-changed-reapproval",
                                }),
                                args.config.metrics_max_entries,
                            )
                            .await;

                            let log_line = format!(
                                "[{}] [{}] {}",
                                blocked_event.timestamp, blocked_event.agent, blocked_event.message
                            );
                            push_stdout(&args.logs, log_line.clone()).await;
                            push_log_message(&args.push_tx, &workdir_string, "stdout", &log_line);
                            push_snapshot(
                                &args.push_tx,
                                &workdir_string,
                                &args.repository,
                                &args.paths,
                                &args.logs,
                                true,
                            )
                            .await;
                        }
                        last_blocked_transition = Some(reapproval_key);
                        continue;
                    }
                    policy_reapproval_work_id = None;
                    if last_blocked_transition
                        .as_deref()
                        .is_some_and(|value| value.ends_with("::POLICY_REAPPROVAL"))
                    {
                        last_blocked_transition = None;
                    }
                }

                let stage = mode_stages[stage_index];
                let waiting_cycle_end_approval =
                    stage_index >= mode_stages.len() - 1 && active_task.status == "done";
                if waiting_cycle_end_approval {
                    // Solo 모드: 승인 없이 자동 CYCLE_END
                    if exec_mode == ExecutionMode::Solo {
                        let solo_end_log = format!(
                            "[{}] [solo-auto] task {} Solo 모드 자동 완료 (SOLO_EXECUTE → CYCLE_END)",
                            Utc::now().to_rfc3339(),
                            active_task.work_id
                        );
                        push_stdout(&args.logs, solo_end_log.clone()).await;
                        push_log_message(&args.push_tx, &workdir_string, "stdout", &solo_end_log);

                        // skip all approval gates — go directly to CYCLE_END completion below
                    } else {
                    let from_stage = mode_stages[mode_stages.len() - 1];
                    let to_stage = "CYCLE_END";
                    let transition_key = build_transition_key(from_stage, to_stage);
                    let split_backlog_gate_required =
                        task_requires_runtime_control_split_backlog_gate(active_task);
                    let auto_follow_up_enabled = args
                        .repository
                        .read_user_settings()
                        .await
                        .ok()
                        .map(|settings| {
                            normalize_runtime_user_settings(settings)
                                .execution
                                .directive_auto_approve
                        })
                        .unwrap_or(false);
                    let follow_up = if auto_follow_up_enabled || split_backlog_gate_required {
                        build_compound_follow_up_suggestion(
                            &args.workdir,
                            &active_task.work_id,
                            &active_task.title,
                        )
                        .await
                    } else {
                        None
                    };
                    let mut has_registered_follow_up = false;

                    if let Some(follow_up) = follow_up.as_ref() {
                        has_registered_follow_up =
                            match read_directive_records_for_paths(&args.paths).await {
                                Ok(directives) => {
                                    has_follow_up_directive_record(&directives, &active_task.work_id)
                                }
                                Err(err) => {
                                    let error_line =
                                        format!("follow-up directive read error: {}", err);
                                    push_stderr(&args.logs, error_line.clone()).await;
                                    push_log_message(
                                        &args.push_tx,
                                        &workdir_string,
                                        "stderr",
                                        &error_line,
                                    );
                                    false
                                }
                            };

                        if !has_registered_follow_up && auto_follow_up_enabled {
                            match register_auto_compound_follow_up_directive(
                                &args.repository,
                                &args.paths,
                                &workdir_string,
                                active_task,
                                &operating_mode,
                                &policy_hash,
                                &follow_up.directive_draft,
                                args.config.metrics_max_entries,
                            )
                            .await
                            {
                                Ok(Some(registered)) => {
                                    let auto_line = format!(
                                        "[{}] [follow-up-auto] originWorkId={} directiveId={} workId={} (trigger={})",
                                        Utc::now().to_rfc3339(),
                                        active_task.work_id,
                                        registered.directive_id,
                                        registered.work_id,
                                        transition_key
                                    );
                                    push_stdout(&args.logs, auto_line.clone()).await;
                                    push_log_message(
                                        &args.push_tx,
                                        &workdir_string,
                                        "stdout",
                                        &auto_line,
                                    );
                                    args.loop_wakeup.notify_one();
                                    has_registered_follow_up = true;
                                    push_snapshot(
                                        &args.push_tx,
                                        &workdir_string,
                                        &args.repository,
                                        &args.paths,
                                        &args.logs,
                                        true,
                                    )
                                    .await;
                                }
                                Ok(None) => {
                                    has_registered_follow_up = true;
                                }
                                Err(err) => {
                                    let error_line = format!(
                                        "follow-up directive auto registration failed (workId={}): {}",
                                        active_task.work_id, err
                                    );
                                    push_stderr(&args.logs, error_line.clone()).await;
                                    push_log_message(
                                        &args.push_tx,
                                        &workdir_string,
                                        "stderr",
                                        &error_line,
                                    );
                                }
                            }
                        }
                    }

                    if split_backlog_gate_required {
                        let split_gate_key = format!(
                            "{}::{}{}",
                            active_task.work_id,
                            transition_key,
                            RUNTIME_CONTROL_SPLIT_BACKLOG_BLOCKED_SUFFIX
                        );
                        if let Some(follow_up) = follow_up.as_ref() {
                            if !has_registered_follow_up {
                                if last_blocked_transition.as_deref() != Some(split_gate_key.as_str()) {
                                    let marker = follow_up_directive_marker(&active_task.work_id);
                                    let blocked_event = RuntimeEvent {
                                        timestamp: now.clone(),
                                        level: "warning".to_string(),
                                        stage: "BLOCKED".to_string(),
                                        agent: "policy-gate".to_string(),
                                        workdir: workdir_string.clone(),
                                        work_id: active_task.work_id.clone(),
                                        operating_mode: operating_mode.clone(),
                                        risk_level: RISK_LEVEL_HIGH.to_string(),
                                        policy_hash: policy_hash.clone(),
                                        title: Some(active_task.title.clone()),
                                        message: format!(
                                            "runtime_control.rs split backlog follow-up directive required before {}. register CEO directive with marker {}. hint: {}",
                                            transition_key,
                                            marker,
                                            follow_up.summary
                                        ),
                                        source: Some("approval-gate-followup".to_string()),
                                    };

                                    if let Some(processed) = runtime_state.processed_events.as_mut() {
                                        *processed += 1;
                                    }
                                    runtime_state.updated_at = now.clone();

                                    recent_events.insert(0, blocked_event.clone());
                                    recent_events.truncate(20);

                                    let live_state = LiveStateFile {
                                        active_task: Some(active_task.clone()),
                                        last_event: Some(blocked_event.clone()),
                                        recent_events: recent_events.clone(),
                                    };

                                    let _ =
                                        args.repository.append_event(&args.paths, &blocked_event).await;
                                    let _ = args
                                        .repository
                                        .write_runtime_state(&args.paths, &runtime_state)
                                        .await;
                                    let _ =
                                        args.repository.write_live_state(&args.paths, &live_state).await;
                                    let _ = append_metrics_event(
                                        &args.paths,
                                        json!({
                                            "eventType": "approval.blocked",
                                            "timestamp": blocked_event.timestamp,
                                            "workdir": blocked_event.workdir,
                                            "workId": blocked_event.work_id,
                                            "operatingMode": blocked_event.operating_mode,
                                            "riskLevel": blocked_event.risk_level,
                                            "policyHash": blocked_event.policy_hash,
                                            "transitionKey": transition_key,
                                            "fromStage": from_stage,
                                            "toStage": to_stage,
                                            "blockedType": "runtime-control-split-backlog",
                                            "requiredDirectiveMarker": marker,
                                            "directiveDraft": follow_up.directive_draft,
                                        }),
                                        args.config.metrics_max_entries,
                                    )
                                    .await;

                                    let log_line = format!(
                                        "[{}] [{}] {}",
                                        blocked_event.timestamp,
                                        blocked_event.agent,
                                        blocked_event.message
                                    );
                                    push_stdout(&args.logs, log_line.clone()).await;
                                    push_log_message(
                                        &args.push_tx,
                                        &workdir_string,
                                        "stdout",
                                        &log_line,
                                    );
                                    push_snapshot(
                                        &args.push_tx,
                                        &workdir_string,
                                        &args.repository,
                                        &args.paths,
                                        &args.logs,
                                        true,
                                    )
                                    .await;
                                }

                                last_blocked_transition = Some(split_gate_key);
                                continue;
                            }

                            if last_blocked_transition.as_deref() == Some(split_gate_key.as_str()) {
                                last_blocked_transition = None;
                            }
                        } else if last_blocked_transition.as_deref() == Some(split_gate_key.as_str()) {
                            last_blocked_transition = None;
                        }
                    }

                    let completed_risk_level = normalize_task_risk(active_task);
                    let follow_up_directive_status = ensure_compound_follow_up_directive(
                        &args.repository,
                        &args.paths,
                        &args.workdir,
                        &workdir_string,
                        &active_task.work_id,
                        &active_task.title,
                        &operating_mode,
                        &completed_risk_level,
                        &policy_hash,
                        &args.logs,
                        &args.push_tx,
                        args.config.metrics_max_entries,
                    )
                    .await;
                    if follow_up_directive_status.enqueued {
                        args.loop_wakeup.notify_one();
                    }

                    if find_approval_rule(&approval_rules, from_stage, to_stage).is_some() {
                        let blocked_key = format!("{}::{}", active_task.work_id, transition_key);
                        let approved = match has_approved_transition(
                            &args.paths,
                            &active_task.work_id,
                            &operating_mode,
                            from_stage,
                            to_stage,
                            &policy_hash,
                        )
                        .await
                        {
                            Ok(value) => value,
                            Err(err) => {
                                let error_line =
                                    format!("approval check error ({}): {}", transition_key, err);
                                push_stderr(&args.logs, error_line.clone()).await;
                                push_log_message(
                                    &args.push_tx,
                                    &workdir_string,
                                    "stderr",
                                    &error_line,
                                );
                                continue;
                            }
                        };

                        if !approved {
                            // directive_auto_approve=true 이면 누락된 승인 이벤트를 자동 주입한다.
                            // (재시작 후 복구, 레거시 task 등 승인이 미리 생성되지 않은 케이스 대응)
                            let auto_approve_enabled = args
                                .repository
                                .read_user_settings()
                                .await
                                .ok()
                                .map(|s| normalize_runtime_user_settings(s).execution.directive_auto_approve)
                                .unwrap_or(false);

                            if auto_approve_enabled {
                                let directive_id = active_task
                                    .directive_id
                                    .as_deref()
                                    .unwrap_or("directive-unknown");
                                let _ = append_metrics_event(
                                    &args.paths,
                                    json!({
                                        "eventType": "approval.validated",
                                        "timestamp": Utc::now().to_rfc3339(),
                                        "workdir": workdir_string,
                                        "directiveId": directive_id,
                                        "workId": active_task.work_id,
                                        "operatingMode": operating_mode,
                                        "riskLevel": normalize_task_risk(active_task),
                                        "policyHash": policy_hash,
                                        "transitionKey": transition_key,
                                        "fromStage": from_stage,
                                        "toStage": to_stage,
                                        "requiredOrgLevels": ["orchestrator"],
                                        "requiresUserApproval": false,
                                        "allowed": true,
                                        "approver": {
                                            "agentId": active_task.assignee,
                                            "displayName": "auto-chief",
                                            "orgLevel": "orchestrator",
                                            "roleName": "strategy-chief",
                                        },
                                        "reason": "directive_auto_approve=true: self-healing 승인 이벤트 자동 주입",
                                    }),
                                    args.config.metrics_max_entries,
                                )
                                .await;
                                last_blocked_transition = None;
                                continue;
                            }

                            if last_blocked_transition.as_deref() != Some(blocked_key.as_str()) {
                                let blocked_event = RuntimeEvent {
                                    timestamp: now.clone(),
                                    level: "warning".to_string(),
                                    stage: "BLOCKED".to_string(),
                                    agent: "policy-gate".to_string(),
                                    workdir: workdir_string.clone(),
                                    work_id: active_task.work_id.clone(),
                                    operating_mode: operating_mode.clone(),
                                    risk_level: RISK_LEVEL_HIGH.to_string(),
                                    policy_hash: policy_hash.clone(),
                                    title: Some(active_task.title.clone()),
                                    message: format!(
                                        "approval required for transition {}. validate approval first.",
                                        transition_key
                                    ),
                                    source: Some("approval-gate".to_string()),
                                };

                                if let Some(processed) = runtime_state.processed_events.as_mut() {
                                    *processed += 1;
                                }
                                runtime_state.updated_at = now.clone();

                                recent_events.insert(0, blocked_event.clone());
                                recent_events.truncate(20);

                                let live_state = LiveStateFile {
                                    active_task: Some(active_task.clone()),
                                    last_event: Some(blocked_event.clone()),
                                    recent_events: recent_events.clone(),
                                };

                                let _ = args.repository.append_event(&args.paths, &blocked_event).await;
                                let _ = args
                                    .repository
                                    .write_runtime_state(&args.paths, &runtime_state)
                                    .await;
                                let _ = args.repository.write_live_state(&args.paths, &live_state).await;
                                let _ = append_metrics_event(
                                    &args.paths,
                                    json!({
                                        "eventType": "approval.blocked",
                                        "timestamp": blocked_event.timestamp,
                                        "workdir": blocked_event.workdir,
                                        "workId": blocked_event.work_id,
                                        "operatingMode": blocked_event.operating_mode,
                                        "riskLevel": blocked_event.risk_level,
                                        "policyHash": blocked_event.policy_hash,
                                        "transitionKey": transition_key,
                                        "fromStage": from_stage,
                                        "toStage": to_stage,
                                    }),
                                    args.config.metrics_max_entries,
                                )
                                .await;

                                let log_line = format!(
                                    "[{}] [{}] {}",
                                    blocked_event.timestamp, blocked_event.agent, blocked_event.message
                                );
                                push_stdout(&args.logs, log_line.clone()).await;
                                push_log_message(&args.push_tx, &workdir_string, "stdout", &log_line);
                                push_snapshot(
                                    &args.push_tx,
                                    &workdir_string,
                                    &args.repository,
                                    &args.paths,
                                    &args.logs,
                                    true,
                                )
                                .await;
                            }

                            last_blocked_transition = Some(blocked_key.clone());
                            let origin_work_id = active_task.work_id.clone();
                            let origin_risk_level = normalize_task_risk(active_task);
                            let _ = active_task;
                            if follow_up_directive_status.ready
                                && let Some(next_index) =
                                    find_next_runnable_task_index_for_follow_up_chain(
                                        &tasks, task_index,
                                    )
                            {
                                let next_work_id = tasks
                                    .get(next_index)
                                    .map(|task| task.work_id.clone())
                                    .unwrap_or_else(|| "-".to_string());
                                let chain_line = format!(
                                    "[{}] [follow-up-auto] CYCLE_END 승인 대기(workId={}) 중 후속 task {} 실행을 계속합니다.",
                                    Utc::now().to_rfc3339(),
                                    origin_work_id,
                                    next_work_id
                                );
                                push_stdout(&args.logs, chain_line.clone()).await;
                                push_log_message(
                                    &args.push_tx,
                                    &workdir_string,
                                    "stdout",
                                    &chain_line,
                                );
                                let _ = append_metrics_event(
                                    &args.paths,
                                    json!({
                                        "eventType": "followup.auto.chain.continued",
                                        "timestamp": Utc::now().to_rfc3339(),
                                        "workdir": workdir_string.clone(),
                                        "originWorkId": origin_work_id,
                                        "nextWorkId": next_work_id,
                                        "operatingMode": operating_mode.clone(),
                                        "riskLevel": origin_risk_level,
                                        "policyHash": policy_hash.clone(),
                                        "transitionKey": transition_key,
                                        "blockedType": "approval-required",
                                    }),
                                    args.config.metrics_max_entries,
                                )
                                .await;
                                task_index = next_index;
                                stage_index = 0;
                            }
                            continue;
                        }

                        let user_blocked_key =
                            format!("{}::{}::USER_FINAL", active_task.work_id, transition_key);
                        let user_approved = match has_user_approved_transition(
                            &args.paths,
                            &active_task.work_id,
                            &operating_mode,
                            &transition_key,
                            &policy_hash,
                        )
                        .await
                        {
                            Ok(value) => value,
                            Err(err) => {
                                let error_line = format!(
                                    "user approval check error ({}): {}",
                                    transition_key, err
                                );
                                push_stderr(&args.logs, error_line.clone()).await;
                                push_log_message(
                                    &args.push_tx,
                                    &workdir_string,
                                    "stderr",
                                    &error_line,
                                );
                                continue;
                            }
                        };
                        if !user_approved {
                            if last_blocked_transition.as_deref() != Some(user_blocked_key.as_str()) {
                                let blocked_event = RuntimeEvent {
                                    timestamp: now.clone(),
                                    level: "warning".to_string(),
                                    stage: "BLOCKED".to_string(),
                                    agent: "policy-gate".to_string(),
                                    workdir: workdir_string.clone(),
                                    work_id: active_task.work_id.clone(),
                                    operating_mode: operating_mode.clone(),
                                    risk_level: RISK_LEVEL_HIGH.to_string(),
                                    policy_hash: policy_hash.clone(),
                                    title: Some(active_task.title.clone()),
                                    message: format!(
                                        "user final approval required for transition {}.",
                                        transition_key
                                    ),
                                    source: Some("approval-gate-user".to_string()),
                                };

                                if let Some(processed) = runtime_state.processed_events.as_mut() {
                                    *processed += 1;
                                }
                                runtime_state.updated_at = now.clone();

                                recent_events.insert(0, blocked_event.clone());
                                recent_events.truncate(20);

                                let live_state = LiveStateFile {
                                    active_task: Some(active_task.clone()),
                                    last_event: Some(blocked_event.clone()),
                                    recent_events: recent_events.clone(),
                                };

                                let _ = args.repository.append_event(&args.paths, &blocked_event).await;
                                let _ = args
                                    .repository
                                    .write_runtime_state(&args.paths, &runtime_state)
                                    .await;
                                let _ = args.repository.write_live_state(&args.paths, &live_state).await;
                                let _ = append_metrics_event(
                                    &args.paths,
                                    json!({
                                        "eventType": "approval.blocked",
                                        "timestamp": blocked_event.timestamp,
                                        "workdir": blocked_event.workdir,
                                        "workId": blocked_event.work_id,
                                        "operatingMode": blocked_event.operating_mode,
                                        "riskLevel": blocked_event.risk_level,
                                        "policyHash": blocked_event.policy_hash,
                                        "transitionKey": transition_key,
                                        "fromStage": from_stage,
                                        "toStage": to_stage,
                                        "blockedType": "user-final-approval",
                                    }),
                                    args.config.metrics_max_entries,
                                )
                                .await;

                                let log_line = format!(
                                    "[{}] [{}] {}",
                                    blocked_event.timestamp, blocked_event.agent, blocked_event.message
                                );
                                push_stdout(&args.logs, log_line.clone()).await;
                                push_log_message(&args.push_tx, &workdir_string, "stdout", &log_line);
                                push_snapshot(
                                    &args.push_tx,
                                    &workdir_string,
                                    &args.repository,
                                    &args.paths,
                                    &args.logs,
                                    true,
                                )
                                .await;
                            }

                            last_blocked_transition = Some(user_blocked_key.clone());
                            let origin_work_id = active_task.work_id.clone();
                            let origin_risk_level = normalize_task_risk(active_task);
                            let _ = active_task;
                            if follow_up_directive_status.ready
                                && let Some(next_index) =
                                    find_next_runnable_task_index_for_follow_up_chain(
                                        &tasks, task_index,
                                    )
                            {
                                let next_work_id = tasks
                                    .get(next_index)
                                    .map(|task| task.work_id.clone())
                                    .unwrap_or_else(|| "-".to_string());
                                let chain_line = format!(
                                    "[{}] [follow-up-auto] 사용자 최종 승인 대기(workId={}) 중 후속 task {} 실행을 계속합니다.",
                                    Utc::now().to_rfc3339(),
                                    origin_work_id,
                                    next_work_id
                                );
                                push_stdout(&args.logs, chain_line.clone()).await;
                                push_log_message(
                                    &args.push_tx,
                                    &workdir_string,
                                    "stdout",
                                    &chain_line,
                                );
                                let _ = append_metrics_event(
                                    &args.paths,
                                    json!({
                                        "eventType": "followup.auto.chain.continued",
                                        "timestamp": Utc::now().to_rfc3339(),
                                        "workdir": workdir_string.clone(),
                                        "originWorkId": origin_work_id,
                                        "nextWorkId": next_work_id,
                                        "operatingMode": operating_mode.clone(),
                                        "riskLevel": origin_risk_level,
                                        "policyHash": policy_hash.clone(),
                                        "transitionKey": transition_key,
                                        "blockedType": "user-final-approval",
                                    }),
                                    args.config.metrics_max_entries,
                                )
                                .await;
                                task_index = next_index;
                                stage_index = 0;
                            }
                            continue;
                        }

                        last_blocked_transition = None;
                    }
                    } // end of else (non-Solo approval path)

                    // CYCLE_END 완료 — 백그라운드에서 사이클 요약본 생성
                    {
                        let summary_work_id = active_task.work_id.clone();
                        let summary_title = active_task.title.clone();
                        let summary_workdir = args.workdir.clone();
                        let summary_company_dir = args.paths.company_dir.clone();
                        let summary_rag_root = args.config.rag_engine_root.clone();
                        let summary_push_tx = args.push_tx.clone();
                        let summary_workdir_string = workdir_string.clone();
                        let summary_logs = args.logs.clone();
                        tokio::spawn(async move {
                            generate_cycle_summary(CycleSummaryArgs {
                                workdir: summary_workdir,
                                work_id: summary_work_id,
                                task_title: summary_title,
                                rag_engine_root: summary_rag_root,
                                push_tx: summary_push_tx,
                                workdir_string: summary_workdir_string,
                                logs: summary_logs,
                                company_dir: summary_company_dir,
                            })
                            .await
                        });
                    }

                    // Experience Store + Reflection Engine (generate_cycle_summary와 병렬)
                    {
                        let ep_work_id = active_task.work_id.clone();
                        let ep_title = active_task.title.clone();
                        let ep_directive_id = active_task.directive_id.clone();
                        let ep_assignee = active_task.assignee.clone();
                        let ep_verification_commands = active_task.verification_commands.clone();
                        let ep_execution_mode = active_task.execution_mode.clone();
                        // Phase 21: 마지막 커밋의 변경 파일 목록 수집
                        let ep_changed_files =
                            read_last_commit_changed_files(&args.workdir).await;
                        let ep_workdir = args.workdir.clone();
                        let ep_company_dir = args.paths.company_dir.clone();
                        let ep_paths = args.paths.clone();
                        let ep_rag_root = args.config.rag_engine_root.clone();
                        let ep_push_tx = args.push_tx.clone();
                        let ep_workdir_string = workdir_string.clone();
                        let ep_logs = args.logs.clone();
                        tokio::spawn(async move {
                            run_experience_and_reflection(ExperienceReflectionSpawnArgs {
                                work_id: ep_work_id,
                                task_title: ep_title,
                                directive_id: ep_directive_id,
                                assignee: ep_assignee,
                                workdir: ep_workdir,
                                company_dir: ep_company_dir,
                                paths: ep_paths,
                                rag_engine_root: ep_rag_root,
                                push_tx: ep_push_tx,
                                workdir_string: ep_workdir_string,
                                logs: ep_logs,
                                verification_commands: ep_verification_commands,
                                changed_files: ep_changed_files,
                                execution_mode: ep_execution_mode,
                            })
                            .await
                        });
                    }

                    let completed_work_id = active_task.work_id.clone();
                    let _ = active_task;
                    // CYCLE_END 직후 capacity를 재평가해 chief 제외 role(lead/member)을 자동 scale-in/out한다.
                    let _ = write_tasks_with_merge(&args.repository, &args.paths, &tasks).await;
                    let runtime_service = RuntimeControlService {
                        repository: args.repository.clone(),
                        llm: args.llm.clone(),
                        config: args.config.clone(),
                        state: args.execution_state.clone(),
                        push_tx: args.push_tx.clone(),
                        loop_wakeups: Arc::new(Mutex::new(HashMap::new())),
                    };
                    let reconcile_reason =
                        format!("cycle-end-auto-reconcile:{}", completed_work_id);
                    if let Err(err) = runtime_service
                        .reconcile_scaling(workdir_string.clone(), None, Some(reconcile_reason))
                        .await
                    {
                        let error_line = format!(
                            "cycle-end scaling reconcile failed (workId={}): {}",
                            completed_work_id, err
                        );
                        push_stderr(&args.logs, error_line.clone()).await;
                        push_log_message(&args.push_tx, &workdir_string, "stderr", &error_line);
                    }

                    stage_index = 0;
                    task_index =
                        find_next_runnable_task_index(&tasks, task_index + 1).unwrap_or(tasks.len());
                    let _ = write_tasks_with_merge(&args.repository, &args.paths, &tasks).await;
                    push_snapshot(
                        &args.push_tx,
                        &workdir_string,
                        &args.repository,
                        &args.paths,
                        &args.logs,
                        true,
                    )
                    .await;
                    continue;
                }

                if stage_index > 0 {
                    let from_stage = mode_stages[stage_index - 1];
                    if find_approval_rule(&approval_rules, from_stage, stage).is_some() {
                        let transition_key = build_transition_key(from_stage, stage);
                        let blocked_key = format!("{}::{}", active_task.work_id, transition_key);
                        let approved = match has_approved_transition(
                            &args.paths,
                            &active_task.work_id,
                            &operating_mode,
                            from_stage,
                            stage,
                            &policy_hash,
                        )
                        .await
                        {
                            Ok(value) => value,
                            Err(err) => {
                                let error_line = format!(
                                    "approval check error ({}): {}",
                                    transition_key, err
                                );
                                push_stderr(&args.logs, error_line.clone()).await;
                                push_log_message(&args.push_tx, &workdir_string, "stderr", &error_line);
                                continue;
                            }
                        };

                        if !approved {
                            // directive_auto_approve=true 이면 누락된 승인 이벤트를 자동 주입한다.
                            let auto_approve_enabled = args
                                .repository
                                .read_user_settings()
                                .await
                                .ok()
                                .map(|s| normalize_runtime_user_settings(s).execution.directive_auto_approve)
                                .unwrap_or(false);

                            if auto_approve_enabled {
                                let directive_id = active_task
                                    .directive_id
                                    .as_deref()
                                    .unwrap_or("directive-unknown");
                                let _ = append_metrics_event(
                                    &args.paths,
                                    json!({
                                        "eventType": "approval.validated",
                                        "timestamp": Utc::now().to_rfc3339(),
                                        "workdir": workdir_string,
                                        "directiveId": directive_id,
                                        "workId": active_task.work_id,
                                        "operatingMode": operating_mode,
                                        "riskLevel": normalize_task_risk(active_task),
                                        "policyHash": policy_hash,
                                        "transitionKey": transition_key,
                                        "fromStage": from_stage,
                                        "toStage": stage,
                                        "requiredOrgLevels": ["orchestrator"],
                                        "requiresUserApproval": false,
                                        "allowed": true,
                                        "approver": {
                                            "agentId": active_task.assignee,
                                            "displayName": "auto-chief",
                                            "orgLevel": "orchestrator",
                                            "roleName": "strategy-chief",
                                        },
                                        "reason": "directive_auto_approve=true: self-healing 승인 이벤트 자동 주입",
                                    }),
                                    args.config.metrics_max_entries,
                                )
                                .await;
                                last_blocked_transition = None;
                                continue;
                            }

                            if last_blocked_transition.as_deref() != Some(blocked_key.as_str()) {
                                let blocked_event = RuntimeEvent {
                                    timestamp: now.clone(),
                                    level: "warning".to_string(),
                                    stage: "BLOCKED".to_string(),
                                    agent: "policy-gate".to_string(),
                                    workdir: workdir_string.clone(),
                                    work_id: active_task.work_id.clone(),
                                    operating_mode: operating_mode.clone(),
                                    risk_level: RISK_LEVEL_HIGH.to_string(),
                                    policy_hash: policy_hash.clone(),
                                    title: Some(active_task.title.clone()),
                                    message: format!(
                                        "approval required for transition {}. validate approval first.",
                                        transition_key
                                    ),
                                    source: Some("approval-gate".to_string()),
                                };

                                if let Some(processed) = runtime_state.processed_events.as_mut() {
                                    *processed += 1;
                                }
                                runtime_state.updated_at = now.clone();

                                recent_events.insert(0, blocked_event.clone());
                                recent_events.truncate(20);

                                let live_state = LiveStateFile {
                                    active_task: Some(active_task.clone()),
                                    last_event: Some(blocked_event.clone()),
                                    recent_events: recent_events.clone(),
                                };

                                let _ = args.repository.append_event(&args.paths, &blocked_event).await;
                                let _ = args.repository.write_runtime_state(&args.paths, &runtime_state).await;
                                let _ = args.repository.write_live_state(&args.paths, &live_state).await;
                                let _ = append_metrics_event(
                                    &args.paths,
                                    json!({
                                        "eventType": "approval.blocked",
                                        "timestamp": blocked_event.timestamp,
                                        "workdir": blocked_event.workdir,
                                        "workId": blocked_event.work_id,
                                        "operatingMode": blocked_event.operating_mode,
                                        "riskLevel": blocked_event.risk_level,
                                        "policyHash": blocked_event.policy_hash,
                                        "transitionKey": transition_key,
                                        "fromStage": from_stage,
                                        "toStage": stage,
                                    }),
                                    args.config.metrics_max_entries,
                                )
                                .await;

                                let log_line = format!(
                                    "[{}] [{}] {}",
                                    blocked_event.timestamp, blocked_event.agent, blocked_event.message
                                );
                                push_stdout(&args.logs, log_line.clone()).await;
                                push_log_message(&args.push_tx, &workdir_string, "stdout", &log_line);
                                push_snapshot(
                                    &args.push_tx,
                                    &workdir_string,
                                    &args.repository,
                                    &args.paths,
                                    &args.logs,
                                    true,
                                )
                                .await;
                            }

                            last_blocked_transition = Some(blocked_key);
                            continue;
                        }

                        last_blocked_transition = None;
                    }
                }

                let settings = match args.repository.read_user_agents().await {
                    Ok(value) => value,
                    Err(err) => {
                        let error_line = format!("agent roster read error: {}", err);
                        push_stderr(&args.logs, error_line.clone()).await;
                        push_log_message(&args.push_tx, &workdir_string, "stderr", &error_line);
                        continue;
                    }
                };
                let mut agents = settings
                    .workdirs
                    .get(workdir_string.as_str())
                    .cloned()
                    .unwrap_or_default();
                if agents.is_empty() {
                    let blocked_key = "SYSTEM::AGENT_ROUTING";
                    if last_blocked_transition.as_deref() != Some(blocked_key) {
                        let blocked_event = RuntimeEvent {
                            timestamp: now.clone(),
                            level: "warning".to_string(),
                            stage: "BLOCKED".to_string(),
                            agent: "policy-gate".to_string(),
                            workdir: workdir_string.clone(),
                            work_id: active_task.work_id.clone(),
                            operating_mode: operating_mode.clone(),
                            risk_level: RISK_LEVEL_HIGH.to_string(),
                            policy_hash: policy_hash.clone(),
                            title: Some(active_task.title.clone()),
                            message:
                                "no registered agents found for this workdir. register agents first."
                                    .to_string(),
                            source: Some("agent-routing".to_string()),
                        };

                        if let Some(processed) = runtime_state.processed_events.as_mut() {
                            *processed += 1;
                        }
                        runtime_state.updated_at = now.clone();

                        recent_events.insert(0, blocked_event.clone());
                        recent_events.truncate(20);

                        let live_state = LiveStateFile {
                            active_task: Some(active_task.clone()),
                            last_event: Some(blocked_event.clone()),
                            recent_events: recent_events.clone(),
                        };

                        let _ = args.repository.append_event(&args.paths, &blocked_event).await;
                        let _ = args.repository.write_runtime_state(&args.paths, &runtime_state).await;
                        let _ = args.repository.write_live_state(&args.paths, &live_state).await;
                        let _ = append_metrics_event(
                            &args.paths,
                            json!({
                                "eventType": "agent-routing.blocked",
                                "timestamp": blocked_event.timestamp,
                                "workdir": blocked_event.workdir,
                                "workId": blocked_event.work_id,
                                "operatingMode": blocked_event.operating_mode,
                                "riskLevel": blocked_event.risk_level,
                                "policyHash": blocked_event.policy_hash,
                                "stage": stage,
                                "reason": blocked_event.message,
                            }),
                            args.config.metrics_max_entries,
                        )
                        .await;

                        let log_line = format!(
                            "[{}] [{}] {}",
                            blocked_event.timestamp, blocked_event.agent, blocked_event.message
                        );
                        push_stdout(&args.logs, log_line.clone()).await;
                        push_log_message(&args.push_tx, &workdir_string, "stdout", &log_line);
                        push_snapshot(
                            &args.push_tx,
                            &workdir_string,
                            &args.repository,
                            &args.paths,
                            &args.logs,
                            true,
                        )
                        .await;
                    }
                    last_blocked_transition = Some(blocked_key.to_string());
                    continue;
                }
                if let Err(reason) = validate_task_required_structured_fields(active_task) {
                    let blocked_key = format!("{}::{}::DIRECTIVE_FIELDS", active_task.work_id, stage);
                    if last_blocked_transition.as_deref() != Some(blocked_key.as_str()) {
                        let blocked_event = RuntimeEvent {
                            timestamp: now.clone(),
                            level: "warning".to_string(),
                            stage: "BLOCKED".to_string(),
                            agent: "directive-validator".to_string(),
                            workdir: workdir_string.clone(),
                            work_id: active_task.work_id.clone(),
                            operating_mode: operating_mode.clone(),
                            risk_level: normalize_task_risk(active_task),
                            policy_hash: policy_hash.clone(),
                            title: Some(active_task.title.clone()),
                            message: format!(
                                "{} 실행 차단: {} (간단 모드에서 scope/검증 초안을 다시 생성해 주세요.)",
                                stage, reason
                            ),
                            source: Some("directive.structured-fields".to_string()),
                        };
                        active_task.status = "blocked".to_string();

                        if let Some(processed) = runtime_state.processed_events.as_mut() {
                            *processed += 1;
                        }
                        runtime_state.updated_at = blocked_event.timestamp.clone();
                        recent_events.insert(0, blocked_event.clone());
                        recent_events.truncate(20);

                        let live_state = LiveStateFile {
                            active_task: Some(active_task.clone()),
                            last_event: Some(blocked_event.clone()),
                            recent_events: recent_events.clone(),
                        };

                        let _ = args.repository.append_event(&args.paths, &blocked_event).await;
                        let _ = args
                            .repository
                            .write_runtime_state(&args.paths, &runtime_state)
                            .await;
                        let _ = args.repository.write_live_state(&args.paths, &live_state).await;
                        let _ = append_metrics_event(
                            &args.paths,
                            json!({
                                "eventType": "stage.execution.blocked",
                                "timestamp": blocked_event.timestamp,
                                "workdir": blocked_event.workdir,
                                "workId": blocked_event.work_id,
                                "stage": stage,
                                "failureKind": "DirectiveFieldMissing",
                                "reason": blocked_event.message,
                            }),
                            args.config.metrics_max_entries,
                        )
                        .await;
                    }

                    last_blocked_transition = Some(blocked_key);
                    stage_index = 0;
                    task_index = find_next_runnable_task_index(&tasks, task_index + 1)
                        .unwrap_or(tasks.len());
                    let _ = write_tasks_with_merge(&args.repository, &args.paths, &tasks).await;
                    continue;
                }

                // WORK 단계 시작 전, chief execution-plan.md 에 명시된 Workstream Owner role 중
                // 미등록된 에이전트를 knowledge-base role doc (없으면 template) 기반으로 자동 생성한다.
                let mut required_work_roles = HashSet::<String>::new();
                if stage == "WORK" {
                    required_work_roles = workstream_agent::ensure_work_agents_from_plan(
                        &args.paths,
                        &active_task.work_id,
                        &mut agents,
                        &workdir_string,
                        &args.push_tx,
                        &*args.repository,
                    )
                    .await;
                }

                let reports_to_map = build_effective_reports_to_map(&agents);
                let org_level_by_id: HashMap<String, String> = agents
                    .iter()
                    .map(|agent| (agent.id.clone(), agent.org_level.clone()))
                    .collect();
                let effective_member_score_policy = match read_policy_override(&args.paths).await {
                    Ok(Some(policy)) => sanitize_member_score_policy(policy),
                    Ok(None) => {
                        sanitize_member_score_policy(runtime_member_score_policy_from_config(
                            &args.config,
                        ))
                    }
                    Err(err) => {
                        let warning_line = format!(
                            "member score policy override load 실패, 기본값 사용: {}",
                            err
                        );
                        push_stderr(&args.logs, warning_line.clone()).await;
                        push_log_message(&args.push_tx, &workdir_string, "stderr", &warning_line);
                        sanitize_member_score_policy(runtime_member_score_policy_from_config(
                            &args.config,
                        ))
                    }
                };
                // Phase 7: 경험 기반 멤버 보너스 계산 (WORK 단계 라우팅에만 실질 효과)
                let experience_bonus_by_agent_id: HashMap<String, i32> = {
                    let member_ids: Vec<String> = agents
                        .iter()
                        .filter(|a| matches!(a.org_level.as_str(), "worker" | "member" | "lead"))
                        .map(|a| a.id.clone())
                        .collect();
                    if member_ids.is_empty() {
                        HashMap::new()
                    } else {
                        let summaries = experience_store::summarize_agent_experience(
                            &args.workdir,
                            &member_ids,
                            20,
                        )
                        .await;
                        summaries
                            .into_iter()
                            .map(|(id, summary)| (id, summary.experience_score))
                            .collect()
                    }
                };
                // Phase 52: 전문성 기반 에이전트 우선 배정
                let expertise_bonus_by_agent_id = {
                    let expertise = experience_store::load_agent_expertise(&args.workdir).await;
                    organization_routing::compute_expertise_bonus_by_agent_id(
                        &active_task.target_files,
                        &expertise,
                    )
                };
                let routing_policy = WorkRoutingPolicy {
                    multi_target_files_threshold: args.config.work_multi_target_files_threshold,
                    multi_domain_threshold: args.config.work_multi_domain_threshold,
                    multi_required_roles_threshold: args
                        .config
                        .work_multi_required_roles_threshold,
                    multi_low_risk_member_limit: args.config.work_multi_low_risk_member_limit,
                    multi_high_risk_member_limit: args.config.work_multi_high_risk_member_limit,
                    scoring: WorkMemberScoringPolicy {
                        base_implementation_profile_bonus: effective_member_score_policy
                            .base_implementation_profile_bonus,
                        backend_match_bonus: effective_member_score_policy.backend_match_bonus,
                        backend_fallback_bonus: effective_member_score_policy.backend_fallback_bonus,
                        rag_match_bonus: effective_member_score_policy.rag_match_bonus,
                        rag_fallback_bonus: effective_member_score_policy.rag_fallback_bonus,
                        frontend_match_bonus: effective_member_score_policy.frontend_match_bonus,
                        frontend_fallback_bonus: effective_member_score_policy
                            .frontend_fallback_bonus,
                        quality_match_bonus: effective_member_score_policy.quality_match_bonus,
                        quality_fallback_bonus: effective_member_score_policy
                            .quality_fallback_bonus,
                        high_risk_bonus: effective_member_score_policy.high_risk_bonus,
                    },
                    experience_bonus_by_agent_id,
                    expertise_bonus_by_agent_id,
                };
                let selected_agents = match resolve_stage_executors(
                    stage,
                    active_task,
                    &agents,
                    &reports_to_map,
                    &org_level_by_id,
                    if stage == "WORK" && !required_work_roles.is_empty() {
                        Some(&required_work_roles)
                    } else {
                        None
                    },
                    routing_policy.clone(),
                ) {
                    Ok(value) => value,
                    Err(err) => {
                        let error_line = format!("stage resolve error: {}", err);
                        push_stderr(&args.logs, error_line.clone()).await;
                        push_log_message(&args.push_tx, &workdir_string, "stderr", &error_line);
                        continue;
                    }
                };
                let execution_settings = match args.repository.read_user_settings().await {
                    Ok(value) => normalize_runtime_user_settings(value).execution,
                    Err(err) => {
                        let error_line = format!(
                            "execution settings read error (fallback to default): {}",
                            err
                        );
                        push_stderr(&args.logs, error_line.clone()).await;
                        push_log_message(&args.push_tx, &workdir_string, "stderr", &error_line);
                        RuntimeExecutionSettings::default()
                    }
                };

                transition_task_status(active_task, stage);
                // 단계 전환 즉시 디스크에 반영 — 장시간 실행 중에도 queue.json이 현재 단계를 보여준다
                // tasks 전체를 borrow하지 않고 active_task만 clone → write_tasks_with_merge가 나머지와 merge
                {
                    let updated = active_task.clone();
                    let _ = write_tasks_with_merge(&args.repository, &args.paths, &[updated]).await;
                }
                let auto_exec_context = if should_auto_execute_stage(stage) {
                    Some((
                        active_task.clone(),
                        selected_agents.clone(),
                        stage.to_string(),
                        operating_mode.clone(),
                        policy_hash.clone(),
                    ))
                } else {
                    None
                };

                for selected_agent in &selected_agents {
                    let agent = selected_agent.id.clone();
                    let role = selected_agent.org_level.clone();
                    let mut message = default_stage_message(active_task, stage);
                    let mut source = Some("template".to_string());
                    let rag_stage_context = RagStageContext {
                        rag_engine_root: args.config.rag_engine_root.as_ref(),
                        workdir: &args.workdir,
                        company_dir: &args.paths.company_dir,
                        stage,
                        role: &role,
                        task: active_task,
                    };

                    if args.llm.is_enabled() {
                        let dod_summary = active_task.dod.join(", ");
                        let guideline_excerpt = build_llm_guideline_excerpt_with_rag(
                            &args.guideline_content,
                            &rag_stage_context,
                            &mut rag_context_cache,
                        )
                        .await;
                        let llm_input = LlmGenerationInput {
                            guideline_excerpt,
                            stage: stage.to_string(),
                            agent: agent.clone(),
                            role: role.clone(),
                            workdir: workdir_string.clone(),
                            operating_mode: operating_mode.clone(),
                            risk_level: RISK_LEVEL_UNKNOWN.to_string(),
                            policy_hash: policy_hash.clone(),
                            stage_intent: stage_prompt(stage).to_string(),
                            work_id: active_task.work_id.clone(),
                            title: active_task.title.clone(),
                            dod_summary,
                            role_prompt: role_prompt(&role).to_string(),
                            role_prompt_version: ROLE_PROMPT_VERSION.to_string(),
                        };

                        match args.llm.generate_stage_message(llm_input).await {
                            Ok(Some(llm_message)) => {
                                message = llm_message;
                                source = Some("llm".to_string());
                            }
                            Ok(None) => {}
                            Err(err) => {
                                let error_line = format!("llm error: {}", err);
                                push_stderr(&args.logs, error_line.clone()).await;
                                push_log_message(
                                    &args.push_tx,
                                    &workdir_string,
                                    "stderr",
                                    &error_line,
                                );
                            }
                        }
                    } else {
                        let (template_with_rag, used_rag) = build_template_stage_message_with_rag(
                            &message,
                            &rag_stage_context,
                            &mut rag_context_cache,
                        )
                        .await;
                        message = template_with_rag;
                        if used_rag {
                            source = Some("template+rag".to_string());
                        }
                    }

                    let event = RuntimeEvent {
                        timestamp: now.clone(),
                        level: stage_level(stage).to_string(),
                        stage: stage.to_string(),
                        agent: agent.clone(),
                        workdir: workdir_string.clone(),
                        work_id: active_task.work_id.clone(),
                        operating_mode: operating_mode.clone(),
                        risk_level: normalize_task_risk(active_task),
                        policy_hash: policy_hash.clone(),
                        title: Some(active_task.title.clone()),
                        message,
                        source,
                    };

                    if let Some(processed) = runtime_state.processed_events.as_mut() {
                        *processed += 1;
                    }
                    runtime_state.updated_at = now.clone();

                    recent_events.insert(0, event.clone());
                    recent_events.truncate(20);

                    let live_state = LiveStateFile {
                        active_task: Some(active_task.clone()),
                        last_event: Some(event.clone()),
                        recent_events: recent_events.clone(),
                    };

                    let _ = args.repository.append_event(&args.paths, &event).await;
                    let _ = args.repository.write_runtime_state(&args.paths, &runtime_state).await;
                    let _ = args.repository.write_live_state(&args.paths, &live_state).await;

                    let log_line =
                        format!("[{}] [{}] {}", event.timestamp, event.agent, event.message);
                    push_stdout(&args.logs, log_line.clone()).await;
                    push_log_message(&args.push_tx, &workdir_string, "stdout", &log_line);
                    push_snapshot(
                        &args.push_tx,
                        &workdir_string,
                        &args.repository,
                        &args.paths,
                        &args.logs,
                        true,
                    )
                    .await;
                }
                if let Some((
                    task_snapshot,
                    selected_agents_snapshot,
                    stage_snapshot,
                    operating_mode_snapshot,
                    policy_hash_snapshot,
                )) = auto_exec_context
                {
                    let stage_execution_key = stage_snapshot.trim().to_uppercase();
                    let blocked_key = format!(
                        "{}::{}_EXECUTION",
                        active_task.work_id, stage_execution_key
                    );
                    let mut failed_agent_id: Option<String> = None;
                    let mut failed_reason: Option<String> = None;
                    let mut active_worktree_session =
                        pending_worktree_sessions.get(&task_snapshot.work_id).cloned();

                    // WORK/SOLO_EXECUTE 단계 시작 시 latest.log 초기화 (이번 사이클 출력만 보관)
                    if stage_execution_key == "WORK" || stage_execution_key == "SOLO_EXECUTE" {
                        if let Some(parent) = args.paths.latest_log_path.parent() {
                            let _ = tokio::fs::create_dir_all(parent).await;
                        }
                        let _ = tokio::fs::OpenOptions::new()
                            .write(true)
                            .truncate(true)
                            .create(true)
                            .open(&args.paths.latest_log_path)
                            .await;
                    }
                    let log_tail = if stage_execution_key == "WORK" || stage_execution_key == "SOLO_EXECUTE" {
                        Some(args.paths.latest_log_path.clone())
                    } else {
                        None
                    };
                    if failed_reason.is_none() && active_worktree_session.is_none() {
                        match recover_runtime_worktree_session(
                            &args.workdir,
                            &execution_settings.base_branch,
                            &task_snapshot.work_id,
                        )
                        .await
                        {
                            Ok(Some(session)) => {
                                let recovered_line = format!(
                                    "[{}] [worktree] recovered workId={} baseBranch={} branch={} path={}",
                                    Utc::now().to_rfc3339(),
                                    task_snapshot.work_id,
                                    session.base_branch,
                                    session.branch,
                                    session.path.to_string_lossy()
                                );
                                push_stdout(&args.logs, recovered_line.clone()).await;
                                push_log_message(
                                    &args.push_tx,
                                    &workdir_string,
                                    "stdout",
                                    &recovered_line,
                                );
                                pending_worktree_sessions
                                    .insert(task_snapshot.work_id.clone(), session.clone());
                                active_worktree_session = Some(session);
                            }
                            Ok(None) => {
                                match prepare_runtime_worktree(
                                    &args.workdir,
                                    &execution_settings.base_branch,
                                    &task_snapshot.work_id,
                                )
                                .await
                                {
                                    Ok(session) => {
                                        let prepared_line = format!(
                                            "[{}] [worktree] prepared workId={} baseBranch={} branch={} path={} stage={}",
                                            Utc::now().to_rfc3339(),
                                            task_snapshot.work_id,
                                            session.base_branch,
                                            session.branch,
                                            session.path.to_string_lossy(),
                                            stage_execution_key
                                        );
                                        push_stdout(&args.logs, prepared_line.clone()).await;
                                        push_log_message(
                                            &args.push_tx,
                                            &workdir_string,
                                            "stdout",
                                            &prepared_line,
                                        );
                                        pending_worktree_sessions
                                            .insert(task_snapshot.work_id.clone(), session.clone());
                                        active_worktree_session = Some(session);
                                    }
                                    Err(error) => {
                                        failed_agent_id = selected_agents_snapshot
                                            .first()
                                            .map(|agent| agent.id.clone());
                                        failed_reason = Some(format!(
                                            "{} 단계 task worktree 준비 실패(baseBranch={}): {}",
                                            stage_execution_key, execution_settings.base_branch, error
                                        ));
                                    }
                                }
                            }
                            Err(error) => {
                                failed_agent_id = selected_agents_snapshot
                                    .first()
                                    .map(|agent| agent.id.clone());
                                failed_reason = Some(format!(
                                    "{} 단계 task worktree 복구 실패(workId={}): {}",
                                    stage_execution_key, task_snapshot.work_id, error
                                ));
                            }
                        }
                    }
                    let execution_workdir_path =
                        active_worktree_session.as_ref().map(|session| session.path.as_path());
                    let execution_git_root = execution_workdir_path.unwrap_or(args.workdir.as_path());

                    if failed_reason.is_none()
                        && stage_execution_key == "WORK"
                        && selected_agents_snapshot.len() > 1
                    {
                        let pre_worktree_snapshot =
                            if let Some(paths) = read_git_changed_paths(execution_git_root).await {
                                let fingerprints =
                                    read_git_changed_path_fingerprints(execution_git_root, &paths)
                                        .await;
                                Some((paths, fingerprints))
                            } else {
                                None
                            };
                        let pre_head_commit_snapshot = read_git_head_commit(execution_git_root).await;
                        let pre_output_artifact_snapshot = read_work_output_artifact_fingerprints(
                            &args.workdir,
                            &task_snapshot.work_id,
                        )
                        .await;
                        let work_plan = build_work_execution_plan(
                            &selected_agents_snapshot,
                            &task_snapshot,
                            routing_policy,
                        );
                        let plan_summary = summarize_work_execution_plan(&work_plan);
                        let orchestrator_line = format!(
                            "[{}] [work-orchestrator] {} {}",
                            Utc::now().to_rfc3339(),
                            task_snapshot.work_id,
                            plan_summary
                        );
                        push_stdout(&args.logs, orchestrator_line.clone()).await;
                        push_log_message(
                            &args.push_tx,
                            &workdir_string,
                            "stdout",
                            &orchestrator_line,
                        );

                        // Phase R6: Cross-Agent Reasoning Debate
                        // multi-agent path + members 존재 시, chief reasoning과 plan context를 비교
                        if !work_plan.workers.is_empty() {
                            let chief_id = selected_agents_snapshot
                                .first()
                                .map(|a| a.id.clone())
                                .unwrap_or_default();
                            let chief_reasoning_path = args.workdir
                                .join(".agentCompany")
                                .join("work")
                                .join(&task_snapshot.work_id)
                                .join("plan")
                                .join(&chief_id)
                                .join("reasoning-trace.md");
                            let chief_reasoning = tokio::fs::read_to_string(&chief_reasoning_path)
                                .await
                                .unwrap_or_default();
                            if !chief_reasoning.trim().is_empty() {
                                if let Some(debate_result) = reasoning_engine::execute_reasoning_debate(
                                    &chief_reasoning,
                                    &plan_summary,
                                    &task_snapshot,
                                    &execution_settings,
                                ).await {
                                    push_agent_stream_message(
                                        &args.push_tx,
                                        &workdir_string,
                                        &chief_id,
                                        "reasoning-debate",
                                        "system",
                                        format!(
                                            "[Phase R6] Cross-Agent Debate: confidence={}, disagreements={}, provider={}",
                                            debate_result.final_confidence,
                                            debate_result.disagreement_areas.len(),
                                            debate_result.provider_used,
                                        ),
                                    );
                                    // debate 결과를 debate-summary.md로 저장
                                    let debate_path = args.workdir
                                        .join(".agentCompany")
                                        .join("work")
                                        .join(&task_snapshot.work_id)
                                        .join("debate-summary.md");
                                    let _ = tokio::fs::write(&debate_path, &debate_result.debate_summary).await;
                                }
                            }
                        }

                        if let Some(lead_agent) = work_plan.lead.clone() {
                            push_agent_stream_message(
                                &args.push_tx,
                                &workdir_string,
                                &lead_agent.id,
                                "work-orchestrator",
                                "system",
                                format!(
                                    "WORK 선행 계획 단계 시작: lead={}({})",
                                    lead_agent.display_name, lead_agent.role_name
                                ),
                            );
                            let lead_outcome = auto_stage_executor::execute_auto_stage_command(
                                &args.push_tx,
                                &args.execution_state,
                                &args.paths,
                                &args.workdir,
                                args.config.rag_engine_root.as_ref(),
                                execution_workdir_path,
                                &task_snapshot,
                                &stage_snapshot,
                                &lead_agent,
                                &operating_mode_snapshot,
                                &policy_hash_snapshot,
                                &execution_settings,
                                args.config.metrics_max_entries,
                                args.config.work_target_file_hit_ratio_threshold,
                                false,
                                log_tail.clone(),
                            )
                            .await;
                            if !lead_outcome.is_success() {
                                failed_agent_id = Some(lead_agent.id.clone());
                                failed_reason = Some(
                                    lead_outcome
                                        .message()
                                        .unwrap_or("원인을 확인할 수 없습니다.")
                                        .to_string(),
                                );
                            }
                        }

                        if failed_reason.is_none() && !work_plan.workers.is_empty() {
                            let mut member_sessions: Vec<(
                                RuntimeUserAgent,
                                RuntimeWorktreeSession,
                            )> = Vec::new();
                            if let Some(integration_session) = active_worktree_session.clone() {
                                let integration_worktree_path = integration_session.path.clone();
                                let integration_branch = integration_session.branch.clone();

                                let lead_checkpoint_message = format!(
                                    "work({}): lead orchestration checkpoint",
                                    task_snapshot.work_id
                                );
                                match checkpoint_runtime_worktree_commit(
                                    integration_worktree_path.as_path(),
                                    &lead_checkpoint_message,
                                )
                                .await
                                {
                                    Ok(Some(commit)) => {
                                        let checkpoint_line = format!(
                                            "[{}] [work-orchestrator] lead checkpoint committed workId={} commit={}",
                                            Utc::now().to_rfc3339(),
                                            task_snapshot.work_id,
                                            commit
                                        );
                                        push_stdout(&args.logs, checkpoint_line.clone()).await;
                                        push_log_message(
                                            &args.push_tx,
                                            &workdir_string,
                                            "stdout",
                                            &checkpoint_line,
                                        );
                                    }
                                    Ok(None) => {}
                                    Err(error) => {
                                        failed_agent_id = work_plan
                                            .lead
                                            .as_ref()
                                            .map(|agent| agent.id.clone())
                                            .or_else(|| {
                                                work_plan.workers.first().map(|agent| agent.id.clone())
                                            });
                                        failed_reason = Some(format!(
                                            "WORK 리드 체크포인트 커밋 실패: {}",
                                            error
                                        ));
                                    }
                                }

                                if failed_reason.is_none() {
                                    let member_total = work_plan.workers.len();
                                    for (member_index, member_agent) in
                                        work_plan.workers.iter().enumerate()
                                    {
                                        let member_worktree_key = format!(
                                            "{}-member-{:02}-{}",
                                            task_snapshot.work_id,
                                            member_index + 1,
                                            member_agent.id
                                        );
                                        match prepare_runtime_worktree(
                                            &args.workdir,
                                            &integration_branch,
                                            &member_worktree_key,
                                        )
                                        .await
                                        {
                                            Ok(member_session) => {
                                                let prepared_line = format!(
                                                    "[{}] [work-orchestrator] member worktree prepared workId={} member={} index={}/{} branch={} path={}",
                                                    Utc::now().to_rfc3339(),
                                                    task_snapshot.work_id,
                                                    member_agent.id,
                                                    member_index + 1,
                                                    member_total,
                                                    member_session.branch,
                                                    member_session.path.to_string_lossy()
                                                );
                                                push_stdout(&args.logs, prepared_line.clone()).await;
                                                push_log_message(
                                                    &args.push_tx,
                                                    &workdir_string,
                                                    "stdout",
                                                    &prepared_line,
                                                );
                                                member_sessions
                                                    .push((member_agent.clone(), member_session));
                                            }
                                            Err(error) => {
                                                failed_agent_id = Some(member_agent.id.clone());
                                                failed_reason = Some(format!(
                                                    "WORK 멤버 worktree 준비 실패(member={}): {}",
                                                    member_agent.id, error
                                                ));
                                                break;
                                            }
                                        }
                                    }
                                }

                                if failed_reason.is_none() && !member_sessions.is_empty() {
                                    let member_parallel_limit =
                                        resolve_work_member_parallel_limit(member_sessions.len());
                                    let parallel_line = format!(
                                        "[{}] [work-orchestrator] {} member 병렬 실행 시작: {}명 (limit={})",
                                        Utc::now().to_rfc3339(),
                                        task_snapshot.work_id,
                                        member_sessions.len(),
                                        member_parallel_limit
                                    );
                                    push_stdout(&args.logs, parallel_line.clone()).await;
                                    push_log_message(
                                        &args.push_tx,
                                        &workdir_string,
                                        "stdout",
                                        &parallel_line,
                                    );

                                    for batch in member_sessions.chunks(member_parallel_limit) {
                                        if failed_reason.is_some() {
                                            break;
                                        }

                                        let member_results = join_all(
                                            batch.iter().map(|(member_agent, member_session)| async {
                                                push_agent_stream_message(
                                                    &args.push_tx,
                                                    &workdir_string,
                                                    &member_agent.id,
                                                    "work-orchestrator",
                                                    "system",
                                                    format!(
                                                        "WORK 병렬 실행 시작: member={}({})",
                                                        member_agent.display_name,
                                                        member_agent.role_name
                                                    ),
                                                );
                                                let member_outcome =
                                                    auto_stage_executor::execute_auto_stage_command(
                                                        &args.push_tx,
                                                        &args.execution_state,
                                                        &args.paths,
                                                        &args.workdir,
                                                        args.config.rag_engine_root.as_ref(),
                                                        Some(member_session.path.as_path()),
                                                        &task_snapshot,
                                                        &stage_snapshot,
                                                        member_agent,
                                                        &operating_mode_snapshot,
                                                        &policy_hash_snapshot,
                                                        &execution_settings,
                                                        args.config.metrics_max_entries,
                                                        args.config
                                                            .work_target_file_hit_ratio_threshold,
                                                        false,
                                                        log_tail.clone(),
                                                    )
                                                    .await;
                                                (
                                                    member_agent.clone(),
                                                    member_session.clone(),
                                                    member_outcome,
                                                )
                                            }),
                                        )
                                        .await;

                                        for (member_agent, member_session, member_outcome) in
                                            member_results
                                        {
                                            if failed_reason.is_some() {
                                                break;
                                            }

                                            if !member_outcome.is_success() {
                                                failed_agent_id = Some(member_agent.id.clone());
                                                failed_reason = Some(
                                                    member_outcome
                                                        .message()
                                                        .unwrap_or("원인을 확인할 수 없습니다.")
                                                        .to_string(),
                                                );
                                                break;
                                            }

                                            let member_checkpoint_message = format!(
                                                "work({}): member {} checkpoint",
                                                task_snapshot.work_id, member_agent.id
                                            );
                                            let member_commit =
                                                match checkpoint_runtime_worktree_commit(
                                                    member_session.path.as_path(),
                                                    &member_checkpoint_message,
                                                )
                                                .await
                                                {
                                                    Ok(commit) => commit,
                                                    Err(error) => {
                                                        failed_agent_id = Some(member_agent.id.clone());
                                                        failed_reason = Some(format!(
                                                            "WORK 멤버 체크포인트 커밋 실패(member={}): {}",
                                                            member_agent.id, error
                                                        ));
                                                        break;
                                                    }
                                                };

                                            let Some(member_commit) = member_commit else {
                                                let no_change_line = format!(
                                                    "[{}] [work-orchestrator] member 결과 skip(변경 없음) workId={} member={}",
                                                    Utc::now().to_rfc3339(),
                                                    task_snapshot.work_id,
                                                    member_agent.id
                                                );
                                                push_stdout(&args.logs, no_change_line.clone()).await;
                                                push_log_message(
                                                    &args.push_tx,
                                                    &workdir_string,
                                                    "stdout",
                                                    &no_change_line,
                                                );
                                                continue;
                                            };

                                            match merge_runtime_branch_into_worktree(
                                                integration_worktree_path.as_path(),
                                                &member_session.branch,
                                            )
                                            .await
                                            {
                                                Ok(merged_commit) => {
                                                    let merged_line = format!(
                                                        "[{}] [work-orchestrator] member 결과 병합 완료 workId={} member={} memberCommit={} mergedHead={}",
                                                        Utc::now().to_rfc3339(),
                                                        task_snapshot.work_id,
                                                        member_agent.id,
                                                        member_commit,
                                                        merged_commit
                                                    );
                                                    push_stdout(&args.logs, merged_line.clone()).await;
                                                    push_log_message(
                                                        &args.push_tx,
                                                        &workdir_string,
                                                        "stdout",
                                                        &merged_line,
                                                    );
                                                }
                                                Err(error) => {
                                                    failed_agent_id = Some(member_agent.id.clone());
                                                    failed_reason = Some(format!(
                                                        "WORK 멤버 결과 병합 실패(member={}): {}",
                                                        member_agent.id, error
                                                    ));
                                                    break;
                                                }
                                            }
                                        }
                                    }
                                }
                            } else {
                                failed_agent_id = work_plan
                                    .lead
                                    .as_ref()
                                    .map(|agent| agent.id.clone())
                                    .or_else(|| work_plan.workers.first().map(|agent| agent.id.clone()));
                                failed_reason = Some(
                                    "WORK 병렬 실행에 필요한 통합 worktree 세션을 찾지 못했습니다."
                                        .to_string(),
                                );
                            }

                            for (member_agent, member_session) in member_sessions {
                                if let Err(cleanup_error) =
                                    cleanup_runtime_worktree(&args.workdir, &member_session).await
                                {
                                    let cleanup_line = format!(
                                        "member worktree 정리 경고(workId={} member={}): {}",
                                        task_snapshot.work_id, member_agent.id, cleanup_error
                                    );
                                    push_stderr(&args.logs, cleanup_line.clone()).await;
                                    push_log_message(
                                        &args.push_tx,
                                        &workdir_string,
                                        "stderr",
                                        &cleanup_line,
                                    );
                                }
                            }
                        }

                        if failed_reason.is_none()
                            && work_plan.lead.is_none()
                            && work_plan.workers.is_empty()
                            && let Some(fallback_agent) = selected_agents_snapshot.first().cloned()
                        {
                            let fallback_outcome = auto_stage_executor::execute_auto_stage_command(
                                &args.push_tx,
                                &args.execution_state,
                                &args.paths,
                                &args.workdir,
                                args.config.rag_engine_root.as_ref(),
                                execution_workdir_path,
                                &task_snapshot,
                                &stage_snapshot,
                                &fallback_agent,
                                &operating_mode_snapshot,
                                &policy_hash_snapshot,
                                &execution_settings,
                                args.config.metrics_max_entries,
                                args.config.work_target_file_hit_ratio_threshold,
                                false,
                                log_tail.clone(),
                            )
                            .await;
                            if !fallback_outcome.is_success() {
                                failed_agent_id = Some(fallback_agent.id.clone());
                                failed_reason = Some(
                                    fallback_outcome
                                        .message()
                                        .unwrap_or("원인을 확인할 수 없습니다.")
                                        .to_string(),
                                );
                            }
                        }

                        if failed_reason.is_none() {
                            let post_output_artifact_snapshot = read_work_output_artifact_fingerprints(
                                &args.workdir,
                                &task_snapshot.work_id,
                            )
                            .await;
                            let post_head_commit_snapshot =
                                read_git_head_commit(execution_git_root).await;
                            let (
                                committed_source_paths,
                                committed_artifact_paths,
                                committed_runtime_internal_paths,
                            ) = classify_committed_work_changes(
                                execution_git_root,
                                pre_head_commit_snapshot.as_deref(),
                                post_head_commit_snapshot.as_deref(),
                                &active_task.work_id,
                            )
                            .await;
                            let output_artifact_changes = classify_changed_paths_by_fingerprints(
                                &pre_output_artifact_snapshot,
                                &post_output_artifact_snapshot,
                            );
                            if let (Some((before_paths, before_fingerprints)), Some(after_paths)) = (
                                pre_worktree_snapshot,
                                read_git_changed_paths(execution_git_root).await,
                            ) {
                                let (
                                    new_source_paths,
                                    new_artifact_paths,
                                    new_runtime_internal_paths,
                                ) = classify_new_work_changes_with_fingerprints(
                                    execution_git_root,
                                    &before_paths,
                                    &after_paths,
                                    &before_fingerprints,
                                    &active_task.work_id,
                                )
                                .await;
                                let mut merged_source_paths =
                                    new_source_paths.into_iter().collect::<HashSet<_>>();
                                merged_source_paths.extend(committed_source_paths.iter().cloned());
                                let mut merged_source_paths =
                                    merged_source_paths.into_iter().collect::<Vec<_>>();
                                merged_source_paths.sort();
                                let mut merged_artifact_paths =
                                    new_artifact_paths.into_iter().collect::<HashSet<_>>();
                                merged_artifact_paths
                                    .extend(committed_artifact_paths.iter().cloned());
                                merged_artifact_paths
                                    .extend(output_artifact_changes.iter().cloned());
                                let mut merged_artifact_paths =
                                    merged_artifact_paths.into_iter().collect::<Vec<_>>();
                                merged_artifact_paths.sort();
                                let mut merged_runtime_internal_paths =
                                    new_runtime_internal_paths.into_iter().collect::<HashSet<_>>();
                                merged_runtime_internal_paths
                                    .extend(committed_runtime_internal_paths.iter().cloned());
                                let mut merged_runtime_internal_paths = merged_runtime_internal_paths
                                    .into_iter()
                                    .collect::<Vec<_>>();
                                merged_runtime_internal_paths.sort();

                                if merged_source_paths.is_empty() {
                                    let runtime_summary =
                                        summarize_paths(&merged_runtime_internal_paths, 6);
                                    let artifact_summary =
                                        summarize_paths(&merged_artifact_paths, 8);
                                    for agent in &selected_agents_snapshot {
                                        push_agent_stream_message(
                                            &args.push_tx,
                                            &workdir_string,
                                            &agent.id,
                                            "work-change-verifier",
                                            "stderr",
                                            format!(
                                                "WORK 결과 반려(오케스트레이션): 프로젝트 소스 변경(.agentCompany/ 밖) 1개 이상이 필수입니다. output artifact changes={}, 신규 내부 상태 변경={}",
                                                artifact_summary, runtime_summary
                                            ),
                                        );
                                    }
                                    failed_agent_id = selected_agents_snapshot
                                        .first()
                                        .map(|agent| agent.id.clone());
                                    failed_reason = Some(format!(
                                        "프로젝트 소스 변경(.agentCompany/ 밖) 1개 이상이 필요합니다. output artifact changes={}, 신규 내부 상태 변경={}",
                                        artifact_summary, runtime_summary
                                    ));
                                } else {
                                    let forbidden_template_paths =
                                        collect_forbidden_template_source_paths(&merged_source_paths);
                                    if !forbidden_template_paths.is_empty() {
                                        let forbidden_summary =
                                            summarize_paths(&forbidden_template_paths, 8);
                                        for agent in &selected_agents_snapshot {
                                            push_agent_stream_message(
                                                &args.push_tx,
                                                &workdir_string,
                                                &agent.id,
                                                "work-change-verifier",
                                                "stderr",
                                                format!(
                                                    "WORK 결과 반려(오케스트레이션): 루트 템플릿 경로(knowledge-base/, rag-agent-core/)는 런타임 개발 대상이 아닙니다. 감지된 변경={}",
                                                    forbidden_summary
                                                ),
                                            );
                                        }
                                        failed_agent_id = selected_agents_snapshot
                                            .first()
                                            .map(|agent| agent.id.clone());
                                        failed_reason = Some(format!(
                                            "루트 템플릿 경로는 수정할 수 없습니다. outputDir 또는 .agentCompany/knowledge-base를 사용하세요. 감지된 변경={}",
                                            forbidden_summary
                                        ));
                                    } else {
                                        let out_of_scope_paths = collect_out_of_scope_source_paths(
                                            &merged_source_paths,
                                            &task_snapshot.target_files,
                                        );
                                        if !out_of_scope_paths.is_empty() {
                                            let out_of_scope_summary =
                                                summarize_paths(&out_of_scope_paths, 8);
                                            let scope_summary =
                                                summarize_paths(&task_snapshot.target_files, 8);
                                            if is_work_scope_violation_guard_enabled() {
                                                failed_agent_id = selected_agents_snapshot
                                                    .first()
                                                    .map(|agent| agent.id.clone());
                                                failed_reason = Some(format!(
                                                    "failureKind=ScopeViolation targetFiles 범위를 벗어난 변경 감지. outOfScope={} allowedScope={}",
                                                    out_of_scope_summary, scope_summary
                                                ));
                                                for agent in &selected_agents_snapshot {
                                                    push_agent_stream_message(
                                                        &args.push_tx,
                                                        &workdir_string,
                                                        &agent.id,
                                                        "work-scope-verifier",
                                                        "stderr",
                                                        format!(
                                                            "WORK 결과 반려(오케스트레이션): failureKind=ScopeViolation outOfScope={} allowedScope={}",
                                                            out_of_scope_summary, scope_summary
                                                        ),
                                                    );
                                                }
                                            } else {
                                                for agent in &selected_agents_snapshot {
                                                    push_agent_stream_message(
                                                        &args.push_tx,
                                                        &workdir_string,
                                                        &agent.id,
                                                        "work-scope-verifier",
                                                        "system",
                                                        format!(
                                                            "경고(오케스트레이션): targetFiles 범위 밖 변경 감지(outOfScope={}, allowedScope={}) — scope guard 비활성으로 계속 진행",
                                                            out_of_scope_summary, scope_summary
                                                        ),
                                                    );
                                                }
                                            }
                                        } else {
                                            let target_file_hit_ratio = compute_target_file_hit_ratio(
                                                &task_snapshot.target_files,
                                                &merged_source_paths,
                                            );
                                            let metric_agent = selected_agents_snapshot
                                                .first()
                                                .cloned()
                                                .or_else(|| work_plan.lead.clone())
                                                .or_else(|| work_plan.workers.first().cloned());
                                            if let Some(metric_agent) = metric_agent {
                                                let _ = reporting::append_work_file_accuracy_metric(
                                                    &args.paths,
                                                    &workdir_string,
                                                    &task_snapshot.work_id,
                                                    &metric_agent.id,
                                                    &metric_agent.org_level,
                                                    target_file_hit_ratio,
                                                    task_snapshot.target_files.len(),
                                                    merged_source_paths.len(),
                                                    args.config.metrics_max_entries,
                                                )
                                                .await;
                                            }
                                            if args.config.work_target_file_hit_ratio_threshold > 0.0
                                                && target_file_hit_ratio + f64::EPSILON
                                                    < args.config.work_target_file_hit_ratio_threshold
                                            {
                                                if is_work_target_coverage_guard_enabled() {
                                                    failed_agent_id = selected_agents_snapshot
                                                        .first()
                                                        .map(|agent| agent.id.clone());
                                                    failed_reason = Some(format!(
                                                        "failureKind=TargetFileCoverageLow targetFiles 적중률 미달. ratio={:.2} threshold={:.2}",
                                                        target_file_hit_ratio,
                                                        args.config.work_target_file_hit_ratio_threshold
                                                    ));
                                                    for agent in &selected_agents_snapshot {
                                                        push_agent_stream_message(
                                                            &args.push_tx,
                                                            &workdir_string,
                                                            &agent.id,
                                                            "work-coverage-verifier",
                                                            "stderr",
                                                            format!(
                                                                "WORK 결과 반려(오케스트레이션): failureKind=TargetFileCoverageLow ratio={:.2} threshold={:.2}",
                                                                target_file_hit_ratio,
                                                                args.config.work_target_file_hit_ratio_threshold
                                                            ),
                                                        );
                                                    }
                                                } else {
                                                    for agent in &selected_agents_snapshot {
                                                        push_agent_stream_message(
                                                            &args.push_tx,
                                                            &workdir_string,
                                                            &agent.id,
                                                            "work-coverage-verifier",
                                                            "system",
                                                            format!(
                                                                "경고(오케스트레이션): targetFiles 적중률 미달(ratio={:.2}, threshold={:.2}) — coverage guard 비활성으로 계속 진행",
                                                                target_file_hit_ratio,
                                                                args.config.work_target_file_hit_ratio_threshold
                                                            ),
                                                        );
                                                    }
                                                }
                                            }
                                            if failed_reason.is_none() {
                                                let verifier_agent = selected_agents_snapshot
                                                    .first()
                                                    .cloned()
                                                    .or_else(|| {
                                                        work_plan
                                                            .lead
                                                            .clone()
                                                            .or_else(|| {
                                                                work_plan.workers.first().cloned()
                                                            })
                                                    });
                                                if let Some(verifier_agent) = verifier_agent {
                                                    let verification_timeout_ms =
                                                        resolve_cli_timeout_ms(&execution_settings);
                                                    if let Err(reason) =
                                                        run_work_verification_commands(
                                                            &args.push_tx,
                                                            &workdir_string,
                                                            &verifier_agent,
                                                            "work-verification-gate",
                                                            execution_git_root,
                                                            &task_snapshot,
                                                            verification_timeout_ms,
                                                        )
                                                        .await
                                                    {
                                                        failed_agent_id =
                                                            Some(verifier_agent.id.clone());
                                                        failed_reason = Some(reason.clone());
                                                        for agent in &selected_agents_snapshot {
                                                            push_agent_stream_message(
                                                                &args.push_tx,
                                                                &workdir_string,
                                                                &agent.id,
                                                                "work-verification-gate",
                                                                "stderr",
                                                                format!(
                                                                    "WORK 결과 반려(오케스트레이션): {}",
                                                                    reason
                                                                ),
                                                            );
                                                        }
                                                    } else {
                                                        let summary =
                                                            summarize_paths(&merged_source_paths, 8);
                                                        for agent in &selected_agents_snapshot {
                                                            push_agent_stream_message(
                                                                &args.push_tx,
                                                                &workdir_string,
                                                                &agent.id,
                                                                "work-change-verifier",
                                                                "system",
                                                                format!(
                                                                    "WORK 소스 변경 확인(오케스트레이션): {}",
                                                                    summary
                                                                ),
                                                            );
                                                        }
                                                    }
                                                } else {
                                                    let summary =
                                                        summarize_paths(&merged_source_paths, 8);
                                                    for agent in &selected_agents_snapshot {
                                                        push_agent_stream_message(
                                                            &args.push_tx,
                                                            &workdir_string,
                                                            &agent.id,
                                                            "work-change-verifier",
                                                            "system",
                                                            format!(
                                                                "WORK 소스 변경 확인(오케스트레이션): {}",
                                                                summary
                                                            ),
                                                        );
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            } else {
                                let merged_source_paths =
                                    committed_source_paths.into_iter().collect::<HashSet<_>>();
                                let mut merged_source_paths =
                                    merged_source_paths.into_iter().collect::<Vec<_>>();
                                merged_source_paths.sort();
                                if merged_source_paths.is_empty() {
                                    let summary = summarize_paths(&output_artifact_changes, 8);
                                    failed_agent_id = selected_agents_snapshot
                                        .first()
                                        .map(|agent| agent.id.clone());
                                    failed_reason = Some(format!(
                                        "WORK는 프로젝트 소스 파일 변경이 필수지만 git 상태를 읽지 못했습니다. output artifact changes={}",
                                        summary
                                    ));
                                    for agent in &selected_agents_snapshot {
                                        push_agent_stream_message(
                                            &args.push_tx,
                                            &workdir_string,
                                            &agent.id,
                                            "work-change-verifier",
                                            "stderr",
                                            format!(
                                                "WORK 결과 반려(오케스트레이션): 소스 변경 검증에 필요한 git 상태를 읽지 못했습니다. output artifact changes={}",
                                                summary
                                            ),
                                        );
                                    }
                                } else {
                                    let forbidden_template_paths =
                                        collect_forbidden_template_source_paths(&merged_source_paths);
                                    if !forbidden_template_paths.is_empty() {
                                        let forbidden_summary =
                                            summarize_paths(&forbidden_template_paths, 8);
                                        failed_agent_id = selected_agents_snapshot
                                            .first()
                                            .map(|agent| agent.id.clone());
                                        failed_reason = Some(format!(
                                            "루트 템플릿 경로는 수정할 수 없습니다. outputDir 또는 .agentCompany/knowledge-base를 사용하세요. 감지된 변경={}",
                                            forbidden_summary
                                        ));
                                        for agent in &selected_agents_snapshot {
                                            push_agent_stream_message(
                                                &args.push_tx,
                                                &workdir_string,
                                                &agent.id,
                                                "work-change-verifier",
                                                "stderr",
                                                format!(
                                                    "WORK 결과 반려(오케스트레이션): 루트 템플릿 경로(knowledge-base/, rag-agent-core/)는 런타임 개발 대상이 아닙니다. 감지된 변경={}",
                                                    forbidden_summary
                                                ),
                                            );
                                        }
                                    } else {
                                        let out_of_scope_paths = collect_out_of_scope_source_paths(
                                            &merged_source_paths,
                                            &task_snapshot.target_files,
                                        );
                                        if !out_of_scope_paths.is_empty() {
                                            let out_of_scope_summary =
                                                summarize_paths(&out_of_scope_paths, 8);
                                            let scope_summary =
                                                summarize_paths(&task_snapshot.target_files, 8);
                                            if is_work_scope_violation_guard_enabled() {
                                                failed_agent_id = selected_agents_snapshot
                                                    .first()
                                                    .map(|agent| agent.id.clone());
                                                failed_reason = Some(format!(
                                                    "failureKind=ScopeViolation targetFiles 범위를 벗어난 변경 감지. outOfScope={} allowedScope={}",
                                                    out_of_scope_summary, scope_summary
                                                ));
                                                for agent in &selected_agents_snapshot {
                                                    push_agent_stream_message(
                                                        &args.push_tx,
                                                        &workdir_string,
                                                        &agent.id,
                                                        "work-scope-verifier",
                                                        "stderr",
                                                        format!(
                                                            "WORK 결과 반려(오케스트레이션): failureKind=ScopeViolation outOfScope={} allowedScope={}",
                                                            out_of_scope_summary, scope_summary
                                                        ),
                                                    );
                                                }
                                            } else {
                                                for agent in &selected_agents_snapshot {
                                                    push_agent_stream_message(
                                                        &args.push_tx,
                                                        &workdir_string,
                                                        &agent.id,
                                                        "work-scope-verifier",
                                                        "system",
                                                        format!(
                                                            "경고(오케스트레이션): targetFiles 범위 밖 변경 감지(outOfScope={}, allowedScope={}) — scope guard 비활성으로 계속 진행",
                                                            out_of_scope_summary, scope_summary
                                                        ),
                                                    );
                                                }
                                            }
                                        } else {
                                            let target_file_hit_ratio = compute_target_file_hit_ratio(
                                                &task_snapshot.target_files,
                                                &merged_source_paths,
                                            );
                                            let metric_agent = selected_agents_snapshot
                                                .first()
                                                .cloned()
                                                .or_else(|| work_plan.lead.clone())
                                                .or_else(|| work_plan.workers.first().cloned());
                                            if let Some(metric_agent) = metric_agent {
                                                let _ = reporting::append_work_file_accuracy_metric(
                                                    &args.paths,
                                                    &workdir_string,
                                                    &task_snapshot.work_id,
                                                    &metric_agent.id,
                                                    &metric_agent.org_level,
                                                    target_file_hit_ratio,
                                                    task_snapshot.target_files.len(),
                                                    merged_source_paths.len(),
                                                    args.config.metrics_max_entries,
                                                )
                                                .await;
                                            }
                                            if args.config.work_target_file_hit_ratio_threshold > 0.0
                                                && target_file_hit_ratio + f64::EPSILON
                                                    < args.config.work_target_file_hit_ratio_threshold
                                            {
                                                if is_work_target_coverage_guard_enabled() {
                                                    failed_agent_id = selected_agents_snapshot
                                                        .first()
                                                        .map(|agent| agent.id.clone());
                                                    failed_reason = Some(format!(
                                                        "failureKind=TargetFileCoverageLow targetFiles 적중률 미달. ratio={:.2} threshold={:.2}",
                                                        target_file_hit_ratio,
                                                        args.config.work_target_file_hit_ratio_threshold
                                                    ));
                                                    for agent in &selected_agents_snapshot {
                                                        push_agent_stream_message(
                                                            &args.push_tx,
                                                            &workdir_string,
                                                            &agent.id,
                                                            "work-coverage-verifier",
                                                            "stderr",
                                                            format!(
                                                                "WORK 결과 반려(오케스트레이션): failureKind=TargetFileCoverageLow ratio={:.2} threshold={:.2}",
                                                                target_file_hit_ratio,
                                                                args.config.work_target_file_hit_ratio_threshold
                                                            ),
                                                        );
                                                    }
                                                } else {
                                                    for agent in &selected_agents_snapshot {
                                                        push_agent_stream_message(
                                                            &args.push_tx,
                                                            &workdir_string,
                                                            &agent.id,
                                                            "work-coverage-verifier",
                                                            "system",
                                                            format!(
                                                                "경고(오케스트레이션): targetFiles 적중률 미달(ratio={:.2}, threshold={:.2}) — coverage guard 비활성으로 계속 진행",
                                                                target_file_hit_ratio,
                                                                args.config.work_target_file_hit_ratio_threshold
                                                            ),
                                                        );
                                                    }
                                                }
                                            }
                                            if failed_reason.is_none() {
                                                let verifier_agent = selected_agents_snapshot
                                                    .first()
                                                    .cloned()
                                                    .or_else(|| {
                                                        work_plan
                                                            .lead
                                                            .clone()
                                                            .or_else(|| {
                                                                work_plan.workers.first().cloned()
                                                            })
                                                    });
                                                if let Some(verifier_agent) = verifier_agent {
                                                    let verification_timeout_ms =
                                                        resolve_cli_timeout_ms(&execution_settings);
                                                    if let Err(reason) =
                                                        run_work_verification_commands(
                                                            &args.push_tx,
                                                            &workdir_string,
                                                            &verifier_agent,
                                                            "work-verification-gate",
                                                            execution_git_root,
                                                            &task_snapshot,
                                                            verification_timeout_ms,
                                                        )
                                                        .await
                                                    {
                                                        failed_agent_id =
                                                            Some(verifier_agent.id.clone());
                                                        failed_reason = Some(reason.clone());
                                                        for agent in &selected_agents_snapshot {
                                                            push_agent_stream_message(
                                                                &args.push_tx,
                                                                &workdir_string,
                                                                &agent.id,
                                                                "work-verification-gate",
                                                                "stderr",
                                                                format!(
                                                                    "WORK 결과 반려(오케스트레이션): {}",
                                                                    reason
                                                                ),
                                                            );
                                                        }
                                                    } else {
                                                        let summary =
                                                            summarize_paths(&merged_source_paths, 8);
                                                        for agent in &selected_agents_snapshot {
                                                            push_agent_stream_message(
                                                                &args.push_tx,
                                                                &workdir_string,
                                                                &agent.id,
                                                                "work-change-verifier",
                                                                "system",
                                                                format!(
                                                                    "WORK 소스 변경 확인(오케스트레이션, commit fallback): {}",
                                                                    summary
                                                                ),
                                                            );
                                                        }
                                                    }
                                                } else {
                                                    let summary =
                                                        summarize_paths(&merged_source_paths, 8);
                                                    for agent in &selected_agents_snapshot {
                                                        push_agent_stream_message(
                                                            &args.push_tx,
                                                            &workdir_string,
                                                            &agent.id,
                                                            "work-change-verifier",
                                                            "system",
                                                            format!(
                                                                "WORK 소스 변경 확인(오케스트레이션, commit fallback): {}",
                                                                summary
                                                            ),
                                                        );
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    } else if failed_reason.is_none()
                        && let Some(selected_agent_snapshot) =
                            selected_agents_snapshot.first().cloned()
                    {
                        let auto_outcome = auto_stage_executor::execute_auto_stage_command(
                            &args.push_tx,
                            &args.execution_state,
                            &args.paths,
                            &args.workdir,
                            args.config.rag_engine_root.as_ref(),
                            execution_workdir_path,
                            &task_snapshot,
                            &stage_snapshot,
                            &selected_agent_snapshot,
                            &operating_mode_snapshot,
                            &policy_hash_snapshot,
                            &execution_settings,
                            args.config.metrics_max_entries,
                            args.config.work_target_file_hit_ratio_threshold,
                            true,
                            log_tail.clone(),
                        )
                        .await;
                        if !auto_outcome.is_success() {
                            failed_agent_id = Some(selected_agent_snapshot.id.clone());
                            failed_reason = Some(
                                auto_outcome
                                    .message()
                                    .unwrap_or("원인을 확인할 수 없습니다.")
                                    .to_string(),
                            );
                        }
                    }

                    if failed_reason.is_none() && stage_execution_key == "COMPOUND" {
                        if let Some(session) =
                            pending_worktree_sessions.remove(&task_snapshot.work_id)
                        {
                            match finalize_runtime_worktree_merge(
                                &args.workdir,
                                &session,
                                &task_snapshot.work_id,
                            )
                            .await
                            {
                                Ok(summary) => {
                                    let merged_line = format!(
                                        "[{}] [worktree] merged workId={} {}",
                                        Utc::now().to_rfc3339(),
                                        task_snapshot.work_id,
                                        summary
                                    );
                                    push_stdout(&args.logs, merged_line.clone()).await;
                                    push_log_message(
                                        &args.push_tx,
                                        &workdir_string,
                                        "stdout",
                                        &merged_line,
                                    );
                                }
                                Err(error) => {
                                    failed_agent_id = failed_agent_id.or_else(|| {
                                        selected_agents_snapshot
                                            .first()
                                            .map(|agent| agent.id.clone())
                                    });
                                    failed_reason =
                                        Some(format!("사이클 종료 병합 실패: {}", error));
                                }
                            }
                        }
                    }

                    // Phase 55: COMPOUND/SOLO_EXECUTE 성공 후 gh PR 자동 생성 (non-blocking spawn)
                    if failed_reason.is_none() && (stage_execution_key == "COMPOUND" || stage_execution_key == "SOLO_EXECUTE") {
                        let pr_workdir = args.workdir.clone();
                        let pr_work_id = task_snapshot.work_id.clone();
                        let pr_directive = task_snapshot.title.clone();
                        let pr_push_tx = args.push_tx.clone();
                        let pr_workdir_string = workdir_string.clone();
                        tokio::spawn(async move {
                            if let Some(pr_url) = progress_tracking::maybe_create_pr(
                                &pr_workdir,
                                &pr_work_id,
                                &pr_directive,
                            )
                            .await
                            {
                                tracing::info!(
                                    "Phase 55: Auto-created PR for work_id={}: {}",
                                    pr_work_id,
                                    pr_url
                                );
                                push_log_message(
                                    &pr_push_tx,
                                    &pr_workdir_string,
                                    "stdout",
                                    &format!(
                                        "[Phase55] COMPOUND 완료 후 PR 자동 생성: {}",
                                        pr_url
                                    ),
                                );
                            }
                        });
                    }

                    // Phase 28: REVIEW 성공 후 review-report.md에서 High 리스크 감지 → ADDITIONAL_WORK 자동 복귀
                    if failed_reason.is_none() && stage_execution_key == "REVIEW" {
                        let chief_agent_id = selected_agents_snapshot
                            .first()
                            .map(|a| a.id.clone())
                            .unwrap_or_default();
                        let review_output_dir = args
                            .workdir
                            .join(".agentCompany")
                            .join("work")
                            .join(&task_snapshot.work_id)
                            .join("review")
                            .join(&chief_agent_id);
                        if let Some(risk_summary) =
                            quality_scoring::parse_review_report_high_risks(&review_output_dir)
                                .await
                        {
                            let phase28_line = format!(
                                "[Phase28] REVIEW High 리스크 감지 → ADDITIONAL_WORK 복귀: {}",
                                risk_summary
                            );
                            push_stdout(&args.logs, phase28_line.clone()).await;
                            push_log_message(
                                &args.push_tx,
                                &workdir_string,
                                "stdout",
                                &phase28_line,
                            );
                            failed_agent_id = Some(chief_agent_id.clone());
                            failed_reason = Some(format!(
                                "failureKind=HighRiskReview {}", risk_summary
                            ));
                        }

                        // Phase 45: REVIEW 완료도 점수 파싱 → 로그 + 이벤트 발행
                        if failed_reason.is_none() {
                            if let Some((achieved, total)) =
                                parse_review_completion_pct(&review_output_dir)
                                    .await
                            {
                                let pct = if total > 0 { achieved * 100 / total } else { 0 };
                                let phase45_line = format!(
                                    "[Phase45] REVIEW 달성도: {}/{} 항목 완료 ({}%%)",
                                    achieved, total, pct
                                );
                                push_stdout(&args.logs, phase45_line.clone()).await;
                                push_log_message(
                                    &args.push_tx,
                                    &workdir_string,
                                    "stdout",
                                    &phase45_line,
                                );
                                let _ = append_metrics_event(
                                    &args.paths,
                                    serde_json::json!({
                                        "eventType": "review.completion_score",
                                        "timestamp": chrono::Utc::now().to_rfc3339(),
                                        "workdir": workdir_string.as_str(),
                                        "workId": task_snapshot.work_id.as_str(),
                                        "achieved": achieved,
                                        "total": total,
                                        "pct": pct,
                                    }),
                                    args.config.metrics_max_entries,
                                )
                                .await;
                            }
                        }
                    }

                    if let Some(reason) = failed_reason.as_deref() {
                        let failed_agent = failed_agent_id
                            .clone()
                            .or_else(|| selected_agents_snapshot.first().map(|agent| agent.id.clone()))
                            .unwrap_or_else(|| "unknown-agent".to_string());

                        if is_task_pause_cancellation_reason(reason) {
                            if let Some(session) = active_worktree_session.clone() {
                                let checkpoint_message = format!(
                                    "work({}): pause checkpoint stage={}",
                                    task_snapshot.work_id, stage_execution_key
                                );
                                match checkpoint_runtime_worktree_commit(
                                    session.path.as_path(),
                                    &checkpoint_message,
                                )
                                .await
                                {
                                    Ok(Some(commit)) => {
                                        let checkpoint_line = format!(
                                            "[{}] [worktree] pause checkpoint committed workId={} stage={} commit={}",
                                            Utc::now().to_rfc3339(),
                                            task_snapshot.work_id,
                                            stage_execution_key,
                                            commit
                                        );
                                        push_stdout(&args.logs, checkpoint_line.clone()).await;
                                        push_log_message(
                                            &args.push_tx,
                                            &workdir_string,
                                            "stdout",
                                            &checkpoint_line,
                                        );
                                    }
                                    Ok(None) => {}
                                    Err(error) => {
                                        let checkpoint_line = format!(
                                            "pause checkpoint 커밋 실패(workId={}, stage={}): {}",
                                            task_snapshot.work_id, stage_execution_key, error
                                        );
                                        push_stderr(&args.logs, checkpoint_line.clone()).await;
                                        push_log_message(
                                            &args.push_tx,
                                            &workdir_string,
                                            "stderr",
                                            &checkpoint_line,
                                        );
                                    }
                                }
                                pending_worktree_sessions
                                    .insert(task_snapshot.work_id.clone(), session);
                            }

                            active_task.status = "paused".to_string();
                            let active_task_snapshot = active_task.clone();
                            let interrupted_event = RuntimeEvent {
                                timestamp: Utc::now().to_rfc3339(),
                                level: "info".to_string(),
                                stage: "PAUSED".to_string(),
                                agent: failed_agent.clone(),
                                workdir: workdir_string.clone(),
                                work_id: active_task_snapshot.work_id.clone(),
                                operating_mode: operating_mode_snapshot.clone(),
                                risk_level: normalize_task_risk(&active_task_snapshot),
                                policy_hash: policy_hash_snapshot.clone(),
                                title: Some(active_task_snapshot.title.clone()),
                                message: format!(
                                    "{} 자동 실행 중단(일시정지 요청): {}. task를 paused로 유지합니다.",
                                    stage_execution_key, reason
                                ),
                                source: Some("auto-cli".to_string()),
                            };

                            if let Some(processed) = runtime_state.processed_events.as_mut() {
                                *processed += 1;
                            }
                            runtime_state.updated_at = interrupted_event.timestamp.clone();

                            recent_events.insert(0, interrupted_event.clone());
                            recent_events.truncate(20);

                            let interrupted_live_state = LiveStateFile {
                                active_task: Some(active_task_snapshot.clone()),
                                last_event: Some(interrupted_event.clone()),
                                recent_events: recent_events.clone(),
                            };

                            let _ = args
                                .repository
                                .append_event(&args.paths, &interrupted_event)
                                .await;
                            let _ = args
                                .repository
                                .write_runtime_state(&args.paths, &runtime_state)
                                .await;
                            let _ = args
                                .repository
                                .write_live_state(&args.paths, &interrupted_live_state)
                                .await;
                            let _ = append_metrics_event(
                                &args.paths,
                                json!({
                                    "eventType": "stage.execution.interrupted",
                                    "timestamp": interrupted_event.timestamp,
                                    "workdir": interrupted_event.workdir,
                                    "workId": interrupted_event.work_id,
                                    "operatingMode": interrupted_event.operating_mode,
                                    "riskLevel": interrupted_event.risk_level,
                                    "policyHash": interrupted_event.policy_hash,
                                    "reason": interrupted_event.message,
                                    "interruptedType": "task-pause-signal",
                                    "stage": stage_execution_key.clone(),
                                    "agent": failed_agent,
                                }),
                                args.config.metrics_max_entries,
                            )
                            .await;

                            let interrupted_line = format!(
                                "[{}] [{}] {}",
                                interrupted_event.timestamp,
                                interrupted_event.agent,
                                interrupted_event.message
                            );
                            push_stdout(&args.logs, interrupted_line.clone()).await;
                            push_log_message(
                                &args.push_tx,
                                &workdir_string,
                                "stdout",
                                &interrupted_line,
                            );
                            push_snapshot(
                                &args.push_tx,
                                &workdir_string,
                                &args.repository,
                                &args.paths,
                                &args.logs,
                                true,
                            )
                            .await;

                            last_blocked_transition = None;
                            stage_index = 0;
                            task_index = find_next_runnable_task_index(&tasks, task_index)
                                .unwrap_or(tasks.len());
                            let _ =
                                write_tasks_with_merge(&args.repository, &args.paths, &tasks).await;
                            continue;
                        }

                        if is_runtime_stop_cancellation_reason(reason) {
                            if let Some(session) = active_worktree_session.clone() {
                                let checkpoint_message = format!(
                                    "work({}): runtime-stop checkpoint stage={}",
                                    task_snapshot.work_id, stage_execution_key
                                );
                                match checkpoint_runtime_worktree_commit(
                                    session.path.as_path(),
                                    &checkpoint_message,
                                )
                                .await
                                {
                                    Ok(Some(commit)) => {
                                        let checkpoint_line = format!(
                                            "[{}] [worktree] runtime-stop checkpoint committed workId={} stage={} commit={}",
                                            Utc::now().to_rfc3339(),
                                            task_snapshot.work_id,
                                            stage_execution_key,
                                            commit
                                        );
                                        push_stdout(&args.logs, checkpoint_line.clone()).await;
                                        push_log_message(
                                            &args.push_tx,
                                            &workdir_string,
                                            "stdout",
                                            &checkpoint_line,
                                        );
                                    }
                                    Ok(None) => {}
                                    Err(error) => {
                                        let checkpoint_line = format!(
                                            "runtime-stop checkpoint 커밋 실패(workId={}, stage={}): {}",
                                            task_snapshot.work_id, stage_execution_key, error
                                        );
                                        push_stderr(&args.logs, checkpoint_line.clone()).await;
                                        push_log_message(
                                            &args.push_tx,
                                            &workdir_string,
                                            "stderr",
                                            &checkpoint_line,
                                        );
                                    }
                                }
                                pending_worktree_sessions
                                    .insert(task_snapshot.work_id.clone(), session);
                            }

                            active_task.status = "pending".to_string();
                            let active_task_snapshot = active_task.clone();
                            let interrupted_event = RuntimeEvent {
                                timestamp: Utc::now().to_rfc3339(),
                                level: "info".to_string(),
                                stage: "PENDING".to_string(),
                                agent: failed_agent.clone(),
                                workdir: workdir_string.clone(),
                                work_id: active_task_snapshot.work_id.clone(),
                                operating_mode: operating_mode_snapshot.clone(),
                                risk_level: normalize_task_risk(&active_task_snapshot),
                                policy_hash: policy_hash_snapshot.clone(),
                                title: Some(active_task_snapshot.title.clone()),
                                message: format!(
                                    "{} 자동 실행 중단(런타임 정지 요청): {}. task를 pending으로 복구합니다.",
                                    stage_execution_key, reason
                                ),
                                source: Some("auto-cli".to_string()),
                            };

                            if let Some(processed) = runtime_state.processed_events.as_mut() {
                                *processed += 1;
                            }
                            runtime_state.updated_at = interrupted_event.timestamp.clone();

                            recent_events.insert(0, interrupted_event.clone());
                            recent_events.truncate(20);

                            let interrupted_live_state = LiveStateFile {
                                active_task: Some(active_task_snapshot.clone()),
                                last_event: Some(interrupted_event.clone()),
                                recent_events: recent_events.clone(),
                            };

                            let _ = args
                                .repository
                                .append_event(&args.paths, &interrupted_event)
                                .await;
                            let _ = args
                                .repository
                                .write_runtime_state(&args.paths, &runtime_state)
                                .await;
                            let _ = args
                                .repository
                                .write_live_state(&args.paths, &interrupted_live_state)
                                .await;
                            let _ = append_metrics_event(
                                &args.paths,
                                json!({
                                    "eventType": "stage.execution.interrupted",
                                    "timestamp": interrupted_event.timestamp,
                                    "workdir": interrupted_event.workdir,
                                    "workId": interrupted_event.work_id,
                                    "operatingMode": interrupted_event.operating_mode,
                                    "riskLevel": interrupted_event.risk_level,
                                    "policyHash": interrupted_event.policy_hash,
                                    "reason": interrupted_event.message,
                                    "interruptedType": "runtime-stop-signal",
                                    "stage": stage_execution_key.clone(),
                                    "agent": failed_agent,
                                }),
                                args.config.metrics_max_entries,
                            )
                            .await;

                            let interrupted_line = format!(
                                "[{}] [{}] {}",
                                interrupted_event.timestamp,
                                interrupted_event.agent,
                                interrupted_event.message
                            );
                            push_stdout(&args.logs, interrupted_line.clone()).await;
                            push_log_message(
                                &args.push_tx,
                                &workdir_string,
                                "stdout",
                                &interrupted_line,
                            );
                            push_snapshot(
                                &args.push_tx,
                                &workdir_string,
                                &args.repository,
                                &args.paths,
                                &args.logs,
                                true,
                            )
                            .await;

                            last_blocked_transition = None;
                            stage_index = 0;
                            task_index = find_next_runnable_task_index(&tasks, task_index)
                                .unwrap_or(tasks.len());
                            let _ =
                                write_tasks_with_merge(&args.repository, &args.paths, &tasks).await;
                            continue;
                        }

                        if let Some(session) = pending_worktree_sessions.remove(&task_snapshot.work_id)
                            && let Err(cleanup_error) =
                                cleanup_runtime_worktree(&args.workdir, &session).await
                        {
                            let cleanup_line = format!(
                                "worktree 정리 경고(workId={}): {}",
                                task_snapshot.work_id, cleanup_error
                            );
                            push_stderr(&args.logs, cleanup_line.clone()).await;
                            push_log_message(
                                &args.push_tx,
                                &workdir_string,
                                "stderr",
                                &cleanup_line,
                            );
                        }

                        active_task.status = "blocked".to_string();
                        let active_task_snapshot = active_task.clone();
                        let active_work_id = active_task_snapshot.work_id.clone();
                        let active_title = active_task_snapshot.title.clone();
                        let active_risk_level = normalize_task_risk(&active_task_snapshot);
                        let mut readjust_task: Option<WorkTask> = None;

                        if last_blocked_transition.as_deref() != Some(blocked_key.as_str()) {
                            let blocked_event = RuntimeEvent {
                                timestamp: Utc::now().to_rfc3339(),
                                level: "warning".to_string(),
                                stage: "BLOCKED".to_string(),
                                agent: failed_agent.clone(),
                                workdir: workdir_string.clone(),
                                work_id: active_work_id.clone(),
                                operating_mode: operating_mode_snapshot.clone(),
                                risk_level: active_risk_level.clone(),
                                policy_hash: policy_hash_snapshot.clone(),
                                title: Some(active_title.clone()),
                                message: format!("{} 자동 실행 실패: {}", stage_execution_key, reason),
                                source: Some("auto-cli".to_string()),
                            };

                            if let Some(processed) = runtime_state.processed_events.as_mut() {
                                *processed += 1;
                            }
                            runtime_state.updated_at = blocked_event.timestamp.clone();

                            recent_events.insert(0, blocked_event.clone());
                            recent_events.truncate(20);

                            let blocked_live_state = LiveStateFile {
                                active_task: Some(active_task_snapshot.clone()),
                                last_event: Some(blocked_event.clone()),
                                recent_events: recent_events.clone(),
                            };

                            let _ = args.repository.append_event(&args.paths, &blocked_event).await;
                            let _ = args
                                .repository
                                .write_runtime_state(&args.paths, &runtime_state)
                                .await;
                            let _ = args
                                .repository
                                .write_live_state(&args.paths, &blocked_live_state)
                                .await;
                            let failure_kind =
                                extract_failure_kind_from_reason(reason).unwrap_or_else(|| {
                                    "Unknown".to_string()
                                });
                            let reason_codes = extract_reason_codes_from_reason(reason);
                            let _ = append_metrics_event(
                                &args.paths,
                                json!({
                                    "eventType": "stage.execution.blocked",
                                    "timestamp": blocked_event.timestamp,
                                    "workdir": blocked_event.workdir,
                                    "workId": blocked_event.work_id,
                                    "operatingMode": blocked_event.operating_mode,
                                    "riskLevel": blocked_event.risk_level,
                                    "policyHash": blocked_event.policy_hash,
                                    "reason": blocked_event.message,
                                    "blockedType": "stage-cli-failure",
                                    "stage": stage_execution_key.clone(),
                                    "agent": blocked_event.agent,
                                    "failureKind": failure_kind,
                                    "reasonCodes": reason_codes,
                                }),
                                args.config.metrics_max_entries,
                            )
                            .await;

                            let blocked_line = format!(
                                "[{}] [{}] {}",
                                blocked_event.timestamp, blocked_event.agent, blocked_event.message
                            );
                            push_stdout(&args.logs, blocked_line.clone()).await;
                            push_log_message(&args.push_tx, &workdir_string, "stdout", &blocked_line);

                            // Phase 28: REVIEW/SOLO_EXECUTE High-Risk도 WORK 실패와 동일하게 ADDITIONAL_WORK readjustment 생성
                            if (stage_execution_key == "WORK" || stage_execution_key == "REVIEW" || stage_execution_key == "SOLO_EXECUTE")
                                && !has_open_readjustment_task(&tasks, &active_work_id)
                            {
                                let max_readjust_depth = resolve_max_readjust_depth();
                                if is_readjust_depth_within_limit(&active_work_id, max_readjust_depth) {
                                    let new_work_id =
                                        next_readjustment_work_id(&tasks, &active_work_id);
                                    let readjust = build_readjustment_task(
                                        &active_task_snapshot,
                                        new_work_id.clone(),
                                        reason,
                                    );
                                    tasks.push(readjust.clone());
                                    readjust_task = Some(readjust.clone());

                                    if execution_settings.directive_auto_approve {
                                        let readjust_directive_id = readjust
                                            .directive_id
                                            .as_deref()
                                            .unwrap_or("directive-unknown");
                                        let auto_approval_actor = read_directive_records_for_paths(&args.paths)
                                            .await
                                            .ok()
                                            .and_then(|directives| {
                                                directives
                                                    .iter()
                                                    .find(|item| item.directive_id == readjust_directive_id)
                                                    .map(|item| item.issued_by.clone())
                                            })
                                            .filter(|value| !value.trim().is_empty())
                                            .unwrap_or_else(|| "ceo-user".to_string());
                                        if let Err(err) = append_auto_approval_events(
                                            &args.paths,
                                            &workdir_string,
                                            readjust_directive_id,
                                            &readjust.work_id,
                                            &operating_mode_snapshot,
                                            &normalize_task_risk(&readjust),
                                            &policy_hash_snapshot,
                                            &readjust.assignee,
                                            &auto_approval_actor,
                                            args.config.metrics_max_entries,
                                        )
                                        .await
                                        {
                                            let error_line = format!(
                                                "readjust auto-approval append failed ({}): {}",
                                                readjust.work_id, err
                                            );
                                            push_stderr(&args.logs, error_line.clone()).await;
                                            push_log_message(
                                                &args.push_tx,
                                                &workdir_string,
                                                "stderr",
                                                &error_line,
                                            );
                                        }
                                    }

                                    let readjust_event = RuntimeEvent {
                                        timestamp: Utc::now().to_rfc3339(),
                                        level: "info".to_string(),
                                        stage: "PLAN".to_string(),
                                        agent: "chief-integration".to_string(),
                                        workdir: workdir_string.clone(),
                                        work_id: readjust.work_id.clone(),
                                        operating_mode: operating_mode_snapshot.clone(),
                                        risk_level: normalize_task_risk(&readjust),
                                        policy_hash: policy_hash_snapshot.clone(),
                                        title: Some(readjust.title.clone()),
                                        message: format!(
                                            "기존 work {} 직접 보정 금지. 재조정을 위한 새 task {} 생성",
                                            active_work_id, readjust.work_id
                                        ),
                                        source: Some("readjustment-task".to_string()),
                                    };

                                    if let Some(processed) = runtime_state.processed_events.as_mut() {
                                        *processed += 1;
                                    }
                                    runtime_state.updated_at = readjust_event.timestamp.clone();

                                    recent_events.insert(0, readjust_event.clone());
                                    recent_events.truncate(20);

                                    let readjust_live_state = LiveStateFile {
                                        active_task: Some(readjust.clone()),
                                        last_event: Some(readjust_event.clone()),
                                        recent_events: recent_events.clone(),
                                    };

                                    let _ = args.repository.append_event(&args.paths, &readjust_event).await;
                                    let _ = args
                                        .repository
                                        .write_runtime_state(&args.paths, &runtime_state)
                                        .await;
                                    let _ = args
                                        .repository
                                        .write_live_state(&args.paths, &readjust_live_state)
                                        .await;
                                    let _ = append_metrics_event(
                                        &args.paths,
                                        json!({
                                            "eventType": "task.readjustment.created",
                                            "timestamp": readjust_event.timestamp,
                                            "workdir": readjust_event.workdir,
                                            "fromWorkId": active_work_id,
                                            "workId": readjust_event.work_id,
                                            "directiveId": readjust.directive_id,
                                            "operatingMode": readjust_event.operating_mode,
                                            "riskLevel": readjust_event.risk_level,
                                            "policyHash": readjust_event.policy_hash,
                                            "reason": reason,
                                        }),
                                        args.config.metrics_max_entries,
                                    )
                                    .await;

                                    let readjust_line = format!(
                                        "[{}] [{}] {}",
                                        readjust_event.timestamp, readjust_event.agent, readjust_event.message
                                    );
                                    push_stdout(&args.logs, readjust_line.clone()).await;
                                    push_log_message(
                                        &args.push_tx,
                                        &workdir_string,
                                        "stdout",
                                        &readjust_line,
                                    );
                                } else {
                                    let skipped_line = format!(
                                        "readjust 생성 생략: maxDepth={} 도달 (workId={}, depth={})",
                                        max_readjust_depth,
                                        active_work_id,
                                        work_readjust_depth(&active_work_id)
                                    );
                                    push_stderr(&args.logs, skipped_line.clone()).await;
                                    push_log_message(
                                        &args.push_tx,
                                        &workdir_string,
                                        "stderr",
                                        &skipped_line,
                                    );
                                    // Phase 53: Maximum readjustment depth reached → emit escalation log event
                                    let escalation_message = format!(
                                        "[ESCALATION] work_id={} has reached maximum readjustment depth ({}). Chief manual intervention required.",
                                        active_work_id, max_readjust_depth
                                    );
                                    tracing::warn!("{}", escalation_message);
                                    push_log_message(
                                        &args.push_tx,
                                        &workdir_string,
                                        "warn",
                                        &escalation_message,
                                    );
                                }
                            }
                            push_snapshot(
                                &args.push_tx,
                                &workdir_string,
                                &args.repository,
                                &args.paths,
                                &args.logs,
                                true,
                            )
                            .await;
                        }

                        last_blocked_transition = Some(blocked_key);
                        if let Some(new_task) = readjust_task {
                            if let Some(index) = tasks
                                .iter()
                                .position(|task| task.work_id == new_task.work_id)
                            {
                                task_index = index;
                                stage_index = 0;
                            }
                        } else {
                            stage_index = 0;
                            task_index = find_next_runnable_task_index(&tasks, task_index + 1)
                                .unwrap_or(tasks.len());
                        }
                        let _ = write_tasks_with_merge(&args.repository, &args.paths, &tasks).await;
                        continue;
                    }

                    let blocked_suffix = format!("::{}_EXECUTION", stage_execution_key);
                    if last_blocked_transition
                        .as_deref()
                        .is_some_and(|value| value.ends_with(blocked_suffix.as_str()))
                    {
                        last_blocked_transition = None;
                    }
                }

                match archive_stage_record_to_history(
                    &args.workdir,
                    active_task,
                    stage,
                    &selected_agents,
                    &operating_mode,
                    &policy_hash,
                )
                .await
                {
                    Ok(Some(history_path)) => {
                        let relative_path = history_path
                            .strip_prefix(&args.workdir)
                            .unwrap_or(history_path.as_path())
                            .to_string_lossy()
                            .to_string();
                        let line = format!(
                            "[{}] [history-archive] {} {} -> {}",
                            Utc::now().to_rfc3339(),
                            active_task.work_id,
                            stage,
                            relative_path
                        );
                        push_stdout(&args.logs, line.clone()).await;
                        push_log_message(&args.push_tx, &workdir_string, "stdout", &line);

                        dispatch_history_reindex(HistoryReindexDispatchArgs {
                            rag_engine_root: args.config.rag_engine_root.clone(),
                            workdir: args.workdir.clone(),
                            company_dir: args.paths.company_dir.clone(),
                            workdir_string: workdir_string.clone(),
                            push_tx: args.push_tx.clone(),
                            logs: args.logs.clone(),
                            trigger: format!(
                                "history-archive:{}:{}",
                                active_task.work_id, stage
                            ),
                        })
                        .await;
                    }
                    Ok(None) => {}
                    Err(err) => {
                        let line = format!(
                            "history archive write failed (workId={}, stage={}): {}",
                            active_task.work_id, stage, err
                        );
                        push_stderr(&args.logs, line.clone()).await;
                        push_log_message(&args.push_tx, &workdir_string, "stderr", &line);
                    }
                }

                if stage == "COMPOUND" {
                    if let Some(session) = pending_worktree_sessions.remove(&active_task.work_id) {
                        match finalize_runtime_worktree_merge(
                            &args.workdir,
                            &session,
                            &active_task.work_id,
                        )
                        .await
                        {
                            Ok(summary) => {
                                let merged_line = format!(
                                    "[{}] [worktree] merged workId={} {}",
                                    Utc::now().to_rfc3339(),
                                    active_task.work_id,
                                    summary
                                );
                                push_stdout(&args.logs, merged_line.clone()).await;
                                push_log_message(
                                    &args.push_tx,
                                    &workdir_string,
                                    "stdout",
                                    &merged_line,
                                );
                            }
                            Err(error) => {
                                let merged_error_line = format!(
                                    "사이클 종료 병합 실패(workId={}): {}",
                                    active_task.work_id, error
                                );
                                push_stderr(&args.logs, merged_error_line.clone()).await;
                                push_log_message(
                                    &args.push_tx,
                                    &workdir_string,
                                    "stderr",
                                    &merged_error_line,
                                );
                            }
                        }
                    }
                    active_task.status = "done".to_string();
                }

                if stage_index < mode_stages.len() - 1 {
                    stage_index += 1;
                    // PLAN / WORK / REVIEW 완료 → 다음 스테이지를 즉시 처리하도록 루프를 깨운다.
                    args.loop_wakeup.notify_one();
                }
                let _ = write_tasks_with_merge(&args.repository, &args.paths, &tasks).await;
            }
        }
    }
}

pub(super) async fn push_snapshot(
    push_tx: &broadcast::Sender<WsPushEvent>,
    workdir: &str,
    repository: &Arc<dyn RuntimeRepository>,
    paths: &RuntimePaths,
    logs: &Arc<RwLock<LogBuffers>>,
    is_running: bool,
) {
    let runtime_state = match repository.read_runtime_state_value(paths).await {
        Ok(value) => value,
        Err(err) => {
            error!("failed to read runtime state: {}", err);
            None
        }
    };
    let live_state = match repository.read_live_state_value(paths).await {
        Ok(value) => value,
        Err(err) => {
            error!("failed to read live state: {}", err);
            None
        }
    };
    let events = match repository.read_events_tail(paths, 30).await {
        Ok(value) => value,
        Err(err) => {
            error!("failed to read events: {}", err);
            vec![]
        }
    };

    let log_values = logs.read().await;
    let tasks = repository.read_tasks(paths).await.unwrap_or_default();

    let snapshot = RuntimeSnapshot {
        workdir: Some(workdir.to_string()),
        initialized: repository.workspace_exists(Path::new(workdir)).await,
        is_running,
        runtime_state,
        live_state,
        events,
        stdout: log_values.stdout_vec(),
        stderr: log_values.stderr_vec(),
        tasks,
    };

    let envelope = build_envelope("runtime:snapshot", snapshot);
    if let Ok(payload) = serde_json::to_value(envelope) {
        let _ = push_tx.send(WsPushEvent {
            workdir: Some(workdir.to_string()),
            payload,
        });
    }
}

pub(super) fn push_log_message(
    push_tx: &broadcast::Sender<WsPushEvent>,
    workdir: &str,
    stream: &str,
    line: &str,
) {
    let payload = RuntimeLogPayload {
        workdir: workdir.to_string(),
        stream: stream.to_string(),
        line: line.to_string(),
        timestamp: Utc::now().to_rfc3339(),
    };

    let envelope = build_envelope("runtime:log", payload);
    if let Ok(value) = serde_json::to_value(envelope) {
        let _ = push_tx.send(WsPushEvent {
            workdir: Some(workdir.to_string()),
            payload: value,
        });
    }
}

pub(super) fn push_agent_stream_message(
    push_tx: &broadcast::Sender<WsPushEvent>,
    workdir: &str,
    agent: &str,
    request_id: &str,
    stream: &str,
    content: impl Into<String>,
) {
    let content = content.into();
    let payload = RuntimeAgentStreamPayload {
        workdir: workdir.to_string(),
        agent: agent.to_string(),
        stream: stream.to_string(),
        content: truncate_stream_payload(&content),
        request_id: request_id.to_string(),
        timestamp: Utc::now().to_rfc3339(),
    };

    let envelope = build_envelope("runtime:agent_stream", payload);
    if let Ok(value) = serde_json::to_value(envelope) {
        let _ = push_tx.send(WsPushEvent {
            workdir: Some(workdir.to_string()),
            payload: value,
        });
    }
}

pub(super) async fn push_stdout(logs: &Arc<RwLock<LogBuffers>>, line: String) {
    let mut write = logs.write().await;
    write.push_stdout(line);
}

pub(super) async fn push_stderr(logs: &Arc<RwLock<LogBuffers>>, line: String) {
    let mut write = logs.write().await;
    write.push_stderr(line);
}

#[allow(dead_code)]
pub(super) fn new_request_id() -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    format!("req-{}", millis)
}
