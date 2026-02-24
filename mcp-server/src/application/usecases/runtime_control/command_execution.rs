use std::{path::PathBuf, process::Stdio, sync::Arc, time::Duration};

use chrono::Utc;
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    process::Command,
    sync::{Mutex, broadcast, oneshot},
    task::JoinHandle,
};
use tracing::warn;

use crate::{
    application::ports::outbound::RuntimePaths,
    domain::runtime::rag_context_policy::truncate_with_ellipsis,
};

#[derive(Debug, Clone)]
pub(super) struct CommandTokenTelemetry {
    pub(super) paths: RuntimePaths,
    pub(super) workdir: String,
    pub(super) work_id: String,
    pub(super) stage: String,
    pub(super) agent_id: String,
    pub(super) org_level: String,
    pub(super) provider: String,
    pub(super) operating_mode: String,
    pub(super) risk_level: String,
    pub(super) policy_hash: String,
    pub(super) estimated_input_tokens: usize,
    pub(super) prompt_chars: usize,
    pub(super) metrics_max_entries: usize,
}

pub(super) struct ExecuteAgentCommandArgs {
    pub(super) push_tx: broadcast::Sender<super::WsPushEvent>,
    pub(super) workdir: PathBuf,
    pub(super) stream_agent: String,
    pub(super) command_label: String,
    pub(super) provider_binary: String,
    pub(super) request_id: String,
    pub(super) cli_args: Vec<String>,
    pub(super) timeout_ms: u64,
    pub(super) cancel_rx: oneshot::Receiver<String>,
    pub(super) execution_state: Arc<Mutex<super::RuntimeExecutionState>>,
    /// CLI stdout을 저장할 파일 경로 (None이면 저장 안 함)
    pub(super) stdout_capture_path: Option<PathBuf>,
    /// WORK 단계 통합 로그 파일 경로: stdout+stderr 모두 append.
    /// "터미널 열기" 기능이 이 파일을 읽는다.
    pub(super) log_tail_path: Option<PathBuf>,
    /// auto-stage prompt 추정치와 provider usage 토큰을 reconcile하기 위한 컨텍스트.
    pub(super) token_telemetry: Option<CommandTokenTelemetry>,
}

#[derive(Debug, Clone, Default)]
struct ProviderUsageObservation {
    input_tokens: usize,
    source_stream: Option<&'static str>,
}

impl ProviderUsageObservation {
    fn observe(&mut self, input_tokens: usize, source_stream: &'static str) {
        if input_tokens == 0 {
            return;
        }

        // 동일 실행에서 여러 usage 라인이 나올 수 있으므로 최대값을 채택한다.
        if input_tokens >= self.input_tokens {
            self.input_tokens = input_tokens;
            self.source_stream = Some(source_stream);
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn wait_for_stream_reader_shutdown(
    mut task: JoinHandle<()>,
    stream_name: &str,
    drain_timeout_ms: u64,
    push_tx: &broadcast::Sender<super::WsPushEvent>,
    workdir: &str,
    stream_agent: &str,
    request_id: &str,
    command_label: &str,
) {
    tokio::select! {
        join_result = &mut task => {
            if let Err(error) = join_result {
                super::push_agent_stream_message(
                    push_tx,
                    workdir,
                    stream_agent,
                    request_id,
                    "stderr",
                    format!(
                        "스트림 리더 종료 오류: label={} requestId={} stream={} error={}",
                        command_label, request_id, stream_name, error
                    ),
                );
            }
        }
        _ = tokio::time::sleep(Duration::from_millis(drain_timeout_ms)) => {
            task.abort();
            let _ = task.await;
            super::push_agent_stream_message(
                push_tx,
                workdir,
                stream_agent,
                request_id,
                "stderr",
                format!(
                    "스트림 리더 종료 타임아웃: label={} requestId={} stream={} drainTimeoutMs={} (reader abort)",
                    command_label, request_id, stream_name, drain_timeout_ms
                ),
            );
        }
    }
}

pub(super) async fn execute_agent_command(
    args: ExecuteAgentCommandArgs,
) -> super::CommandExecutionOutcome {
    let ExecuteAgentCommandArgs {
        push_tx,
        workdir,
        stream_agent,
        command_label,
        provider_binary,
        request_id,
        cli_args,
        timeout_ms,
        mut cancel_rx,
        execution_state,
        stdout_capture_path,
        log_tail_path,
        token_telemetry,
    } = args;
    let workdir_string = workdir.to_string_lossy().to_string();
    let rendered_command = format!("{} {}", provider_binary, cli_args.join(" "));
    let started_at = Utc::now();
    let started_at_rfc3339 = started_at.to_rfc3339();

    super::push_agent_stream_message(
        &push_tx,
        &workdir_string,
        &stream_agent,
        &request_id,
        "system",
        format!("실행 시작: {}", rendered_command),
    );

    let mut child = match Command::new(&provider_binary)
        .args(&cli_args)
        .current_dir(&workdir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(error) => {
            super::push_agent_stream_message(
                &push_tx,
                &workdir_string,
                &stream_agent,
                &request_id,
                "stderr",
                format!("실행 실패: {}", error),
            );
            remove_active_command(&execution_state, &request_id).await;
            return super::CommandExecutionOutcome::failed(format!("실행 실패: {}", error));
        }
    };
    let pid_display = child
        .id()
        .map(|pid| pid.to_string())
        .unwrap_or_else(|| "-".to_string());
    let started_monotonic = std::time::Instant::now();
    super::push_agent_stream_message(
        &push_tx,
        &workdir_string,
        &stream_agent,
        &request_id,
        "system",
        format!(
            "프로세스 시작: label={} requestId={} pid={} timeoutMs={} startedAt={}",
            command_label, request_id, pid_display, timeout_ms, started_at_rfc3339
        ),
    );

    let usage_observation = Arc::new(Mutex::new(ProviderUsageObservation::default()));

    let mut stdout_task = None;
    if let Some(stdout) = child.stdout.take() {
        let push_tx_clone = push_tx.clone();
        let workdir_clone = workdir_string.clone();
        let stream_agent_clone = stream_agent.clone();
        let request_id_clone = request_id.clone();
        let log_tail_path_clone = log_tail_path.clone();
        let usage_observation_clone = usage_observation.clone();
        // stdout_capture_path가 있으면 UI 스트림과 동시에 파일로도 저장한다.
        // 파일은 .agentCompany/work/{work_id}/{stage}/{agent_id}/ 하위 내부 캡처 로그 경로다.
        // 서버 재시작 후에도 실행 중 스트림을 파일로 확인할 수 있다.
        stdout_task = Some(tokio::spawn(async move {
            use tokio::io::AsyncWriteExt as _;
            let mut capture_file = if let Some(ref path) = stdout_capture_path {
                tokio::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(path)
                    .await
                    .ok()
            } else {
                None
            };
            let mut tail_file = if let Some(ref path) = log_tail_path_clone {
                tokio::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(path)
                    .await
                    .ok()
            } else {
                None
            };
            let mut lines = BufReader::new(stdout).lines();
            loop {
                match lines.next_line().await {
                    Ok(Some(line)) => {
                        observe_provider_usage_line(&usage_observation_clone, &line, "stdout")
                            .await;

                        super::push_agent_stream_message(
                            &push_tx_clone,
                            &workdir_clone,
                            &stream_agent_clone,
                            &request_id_clone,
                            "stdout",
                            line.clone(),
                        );
                        // 산출물 파일에도 한 줄씩 append
                        if let Some(ref mut f) = capture_file {
                            let _ = f.write_all(line.as_bytes()).await;
                            let _ = f.write_all(b"\n").await;
                        }
                        // 터미널 로그 파일에도 append
                        if let Some(ref mut f) = tail_file {
                            let _ = f.write_all(line.as_bytes()).await;
                            let _ = f.write_all(b"\n").await;
                        }
                    }
                    Ok(None) => break,
                    Err(error) => {
                        super::push_agent_stream_message(
                            &push_tx_clone,
                            &workdir_clone,
                            &stream_agent_clone,
                            &request_id_clone,
                            "stderr",
                            format!("stdout 읽기 실패: {}", error),
                        );
                        break;
                    }
                }
            }
        }));
    }

    let mut stderr_task = None;
    if let Some(stderr) = child.stderr.take() {
        let push_tx_clone = push_tx.clone();
        let workdir_clone = workdir_string.clone();
        let stream_agent_clone = stream_agent.clone();
        let request_id_clone = request_id.clone();
        let log_tail_path_clone = log_tail_path.clone();
        let usage_observation_clone = usage_observation.clone();
        stderr_task = Some(tokio::spawn(async move {
            use tokio::io::AsyncWriteExt as _;
            let mut tail_file = if let Some(ref path) = log_tail_path_clone {
                tokio::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(path)
                    .await
                    .ok()
            } else {
                None
            };
            let mut lines = BufReader::new(stderr).lines();
            loop {
                match lines.next_line().await {
                    Ok(Some(line)) => {
                        observe_provider_usage_line(&usage_observation_clone, &line, "stderr")
                            .await;

                        super::push_agent_stream_message(
                            &push_tx_clone,
                            &workdir_clone,
                            &stream_agent_clone,
                            &request_id_clone,
                            "stderr",
                            line.clone(),
                        );
                        if let Some(ref mut f) = tail_file {
                            let _ = f.write_all(b"[stderr] ").await;
                            let _ = f.write_all(line.as_bytes()).await;
                            let _ = f.write_all(b"\n").await;
                        }
                    }
                    Ok(None) => break,
                    Err(error) => {
                        super::push_agent_stream_message(
                            &push_tx_clone,
                            &workdir_clone,
                            &stream_agent_clone,
                            &request_id_clone,
                            "stderr",
                            format!("stderr 읽기 실패: {}", error),
                        );
                        break;
                    }
                }
            }
        }));
    }

    let outcome = tokio::select! {
        cancel_reason = &mut cancel_rx => {
            let (cancel_source, reason) = match cancel_reason {
                Ok(value) => ("explicit-signal", value),
                Err(_) => ("channel-closed", "CANCEL_CHANNEL_CLOSED".to_string()),
            };
            if let Err(error) = child.kill().await {
                super::push_agent_stream_message(
                    &push_tx,
                    &workdir_string,
                    &stream_agent,
                    &request_id,
                    "stderr",
                    format!("실행 취소 kill 실패: {}", error),
                );
            }
            let duration_ms = started_monotonic.elapsed().as_millis();

            if let Err(error) = child.wait().await {
                super::push_agent_stream_message(
                    &push_tx,
                    &workdir_string,
                    &stream_agent,
                    &request_id,
                    "stderr",
                    format!("취소 후 프로세스 종료 대기 실패: {}", error),
                );
            }

            super::push_agent_stream_message(
                &push_tx,
                &workdir_string,
                &stream_agent,
                &request_id,
                "system",
                format!(
                    "실행 취소: label={} requestId={} pid={} source={} reason={} durationMs={}",
                    command_label, request_id, pid_display, cancel_source, reason, duration_ms
                ),
            );
            super::CommandExecutionOutcome::failed(format!(
                "실행 취소: {} (source={}, requestId={}, pid={}, durationMs={})",
                reason, cancel_source, request_id, pid_display, duration_ms
            ))
        }
        wait_result = tokio::time::timeout(Duration::from_millis(timeout_ms), child.wait()) => {
            match wait_result {
                Ok(Ok(status)) => {
                    let duration_ms = started_monotonic.elapsed().as_millis();
                    let ended_at_rfc3339 = Utc::now().to_rfc3339();
                    let status_detail = super::format_exit_status_detail(&status);
                    let status_message = format!(
                        "실행 종료: label={} requestId={} pid={} {} durationMs={} startedAt={} endedAt={}",
                        command_label, request_id, pid_display, status_detail, duration_ms, started_at_rfc3339, ended_at_rfc3339
                    );
                    super::push_agent_stream_message(
                        &push_tx,
                        &workdir_string,
                        &stream_agent,
                        &request_id,
                        "system",
                        status_message,
                    );
                    if status.success() {
                        super::CommandExecutionOutcome::Succeeded
                    } else {
                        warn!(
                            "command non-zero exit: label={}, request_id={}, pid={}, status_detail={}",
                            command_label, request_id, pid_display, status_detail
                        );
                        super::CommandExecutionOutcome::failed(format!(
                            "실행 종료: non-zero exit ({}, requestId={}, pid={}, durationMs={})",
                            status_detail, request_id, pid_display, duration_ms
                        ))
                    }
                }
                Ok(Err(error)) => {
                    let duration_ms = started_monotonic.elapsed().as_millis();
                    super::push_agent_stream_message(
                        &push_tx,
                        &workdir_string,
                        &stream_agent,
                        &request_id,
                        "stderr",
                        format!("프로세스 종료 대기 실패: {}", error),
                    );
                    super::CommandExecutionOutcome::failed(format!(
                        "프로세스 종료 대기 실패: {} (requestId={}, pid={}, durationMs={})",
                        error, request_id, pid_display, duration_ms
                    ))
                }
                Err(_) => {
                    let duration_ms = started_monotonic.elapsed().as_millis();
                    let kill_result = child.kill().await;
                    let wait_after_kill = child.wait().await;
                    let post_kill = match wait_after_kill {
                        Ok(status) => super::format_exit_status_detail(&status),
                        Err(error) => format!("wait-error: {}", error),
                    };
                    super::push_agent_stream_message(
                        &push_tx,
                        &workdir_string,
                        &stream_agent,
                        &request_id,
                        "stderr",
                        format!(
                            "실행 시간 초과: {}ms (label={}, requestId={}, pid={}, durationMs={}, killResult={}, postKill={})",
                            timeout_ms,
                            command_label,
                            request_id,
                            pid_display,
                            duration_ms,
                            if kill_result.is_ok() { "ok" } else { "err" },
                            post_kill
                        ),
                    );
                    super::CommandExecutionOutcome::failed(format!(
                        "실행 시간 초과: {}ms (requestId={}, pid={}, durationMs={}, postKill={})",
                        timeout_ms, request_id, pid_display, duration_ms, post_kill
                    ))
                }
            }
        }
    };

    let drain_timeout_ms = super::resolve_stream_drain_timeout_ms();
    let has_stream_reader = stdout_task.is_some() || stderr_task.is_some();
    if has_stream_reader {
        super::push_agent_stream_message(
            &push_tx,
            &workdir_string,
            &stream_agent,
            &request_id,
            "system",
            format!(
                "후처리 시작: stream-reader 종료 대기 (label={} requestId={} drainTimeoutMs={})",
                command_label, request_id, drain_timeout_ms
            ),
        );
    }

    if let Some(task) = stdout_task {
        wait_for_stream_reader_shutdown(
            task,
            "stdout",
            drain_timeout_ms,
            &push_tx,
            &workdir_string,
            &stream_agent,
            &request_id,
            &command_label,
        )
        .await;
    }
    if let Some(task) = stderr_task {
        wait_for_stream_reader_shutdown(
            task,
            "stderr",
            drain_timeout_ms,
            &push_tx,
            &workdir_string,
            &stream_agent,
            &request_id,
            &command_label,
        )
        .await;
    }

    if has_stream_reader {
        super::push_agent_stream_message(
            &push_tx,
            &workdir_string,
            &stream_agent,
            &request_id,
            "system",
            format!(
                "후처리 완료: stream-reader 종료 (label={} requestId={})",
                command_label, request_id
            ),
        );
    }

    if let Some(token_telemetry) = token_telemetry {
        append_token_calibration_metric(
            &push_tx,
            &workdir_string,
            &stream_agent,
            &request_id,
            &usage_observation,
            &token_telemetry,
        )
        .await;
    }

    remove_active_command(&execution_state, &request_id).await;

    let outcome_detail = outcome
        .message()
        .map(|value| truncate_with_ellipsis(value, 220))
        .unwrap_or_else(|| "ok".to_string());
    super::push_agent_stream_message(
        &push_tx,
        &workdir_string,
        &stream_agent,
        &request_id,
        "system",
        format!(
            "실행 결과 요약: label={} requestId={} outcome={} detail={}",
            command_label,
            request_id,
            if outcome.is_success() {
                "success"
            } else {
                "failed"
            },
            outcome_detail
        ),
    );

    outcome
}

async fn observe_provider_usage_line(
    observation: &Arc<Mutex<ProviderUsageObservation>>,
    line: &str,
    source_stream: &'static str,
) {
    let Some(input_tokens) = super::reporting::extract_provider_usage_input_tokens(line) else {
        return;
    };

    let mut guard = observation.lock().await;
    guard.observe(input_tokens, source_stream);
}

async fn append_token_calibration_metric(
    push_tx: &broadcast::Sender<super::WsPushEvent>,
    workdir: &str,
    stream_agent: &str,
    request_id: &str,
    observation: &Arc<Mutex<ProviderUsageObservation>>,
    token_telemetry: &CommandTokenTelemetry,
) {
    let observed = observation.lock().await.clone();
    if observed.input_tokens == 0 {
        return;
    }

    if let Err(error) = super::reporting::append_stage_input_token_calibration_metric(
        &token_telemetry.paths,
        &token_telemetry.workdir,
        &token_telemetry.work_id,
        &token_telemetry.stage,
        &token_telemetry.agent_id,
        &token_telemetry.org_level,
        &token_telemetry.provider,
        &token_telemetry.operating_mode,
        &token_telemetry.risk_level,
        &token_telemetry.policy_hash,
        token_telemetry.estimated_input_tokens,
        observed.input_tokens,
        token_telemetry.prompt_chars,
        token_telemetry.metrics_max_entries,
    )
    .await
    {
        super::push_agent_stream_message(
            push_tx,
            workdir,
            stream_agent,
            request_id,
            "stderr",
            format!("stage input calibration telemetry 기록 실패: {}", error),
        );
        return;
    }

    let scale = if token_telemetry.estimated_input_tokens == 0 {
        1.0
    } else {
        observed.input_tokens as f64 / token_telemetry.estimated_input_tokens as f64
    };
    super::push_agent_stream_message(
        push_tx,
        workdir,
        stream_agent,
        request_id,
        "system",
        format!(
            "input token calibration 수집: estimated={} provider={} scale={:.3} source={}",
            token_telemetry.estimated_input_tokens,
            observed.input_tokens,
            scale,
            observed.source_stream.unwrap_or("unknown")
        ),
    );
}

async fn remove_active_command(
    execution_state: &Arc<Mutex<super::RuntimeExecutionState>>,
    request_id: &str,
) {
    let mut state = execution_state.lock().await;
    state.active_commands.remove(request_id);
}
