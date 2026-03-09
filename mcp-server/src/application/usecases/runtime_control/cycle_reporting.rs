use std::{
    collections::{HashMap, VecDeque},
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Arc, OnceLock},
};

use chrono::Utc;
use tokio::{
    fs,
    io::{AsyncBufReadExt, BufReader},
    process::Command,
    sync::{Mutex, RwLock, broadcast},
    time::Instant,
};
use tracing::{info, warn};

use super::{
    LogBuffers, WsPushEvent,
    archive, quality_scoring,
    push_log_message, push_stderr, push_stdout, runtime_workdir_key,
    rag_context::reindex_rag_history_domain,
    runtime_environment::{
        format_exit_status_detail, resolve_rag_reindex_mode_runtime,
        should_emit_rag_progress_line,
    },
};
use crate::domain::runtime::truncate_with_ellipsis;

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
pub(super) struct HistoryReindexQueueState {
    pub running: bool,
    pub queued: bool,
}

#[derive(Debug, Clone)]
pub(super) struct RagReindexDispatchArgs {
    pub rag_engine_root: PathBuf,
    pub uv_binary_arg: String,
    pub workdir: PathBuf,
    pub workdir_display: String,
    pub domain: Option<String>,
    pub push_tx: broadcast::Sender<WsPushEvent>,
}

#[derive(Debug, Default)]
pub(super) struct RagReindexQueueState {
    pub running: bool,
    pub queued_keys: VecDeque<String>,
    pub queued_jobs: HashMap<String, RagReindexDispatchArgs>,
}

#[derive(Debug, Clone)]
pub(super) struct CycleReportProgress {
    pub phase: String,
    pub message: String,
    pub updated_at: String,
}

#[derive(Clone)]
pub(super) struct HistoryReindexDispatchArgs {
    pub rag_engine_root: Option<PathBuf>,
    pub workdir: PathBuf,
    pub company_dir: PathBuf,
    pub workdir_string: String,
    pub push_tx: broadcast::Sender<WsPushEvent>,
    pub logs: Arc<RwLock<LogBuffers>>,
    pub trigger: String,
}

pub(super) struct CycleSummaryArgs {
    pub workdir: PathBuf,
    pub work_id: String,
    pub task_title: String,
    pub rag_engine_root: Option<PathBuf>,
    pub push_tx: broadcast::Sender<WsPushEvent>,
    pub workdir_string: String,
    pub logs: Arc<RwLock<LogBuffers>>,
    pub company_dir: PathBuf,
}

// ---------------------------------------------------------------------------
// Statics
// ---------------------------------------------------------------------------

static RAG_REINDEX_QUEUE: OnceLock<Mutex<RagReindexQueueState>> = OnceLock::new();
static HISTORY_REINDEX_QUEUE: OnceLock<Mutex<HashMap<String, HistoryReindexQueueState>>> =
    OnceLock::new();
static CYCLE_REPORT_PROGRESS: OnceLock<Mutex<HashMap<String, CycleReportProgress>>> =
    OnceLock::new();

// ---------------------------------------------------------------------------
// Cycle report progress
// ---------------------------------------------------------------------------

pub(super) fn cycle_report_progress_store() -> &'static Mutex<HashMap<String, CycleReportProgress>>
{
    CYCLE_REPORT_PROGRESS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(super) fn cycle_report_progress_key(workdir: &Path, work_id: &str) -> String {
    format!("{}::{}", runtime_workdir_key(workdir), work_id)
}

pub(super) async fn set_cycle_report_progress(
    workdir: &Path,
    work_id: &str,
    phase: &str,
    message: &str,
) {
    let key = cycle_report_progress_key(workdir, work_id);
    let mut progress = cycle_report_progress_store().lock().await;
    progress.insert(
        key,
        CycleReportProgress {
            phase: phase.to_string(),
            message: message.to_string(),
            updated_at: Utc::now().to_rfc3339(),
        },
    );
}

pub(super) async fn read_cycle_report_progress(
    workdir: &Path,
    work_id: &str,
) -> Option<CycleReportProgress> {
    let key = cycle_report_progress_key(workdir, work_id);
    let progress = cycle_report_progress_store().lock().await;
    progress.get(&key).cloned()
}

pub(super) async fn clear_cycle_report_progress(workdir: &Path, work_id: &str) {
    let key = cycle_report_progress_key(workdir, work_id);
    let mut progress = cycle_report_progress_store().lock().await;
    progress.remove(&key);
}

// ---------------------------------------------------------------------------
// History / Archive helpers
// ---------------------------------------------------------------------------

pub(super) async fn collect_history_files_for_work(
    workdir: &Path,
    work_id: &str,
) -> Vec<(String, String)> {
    archive::collect_history_files_for_work(workdir, work_id).await
}

/// 마크다운 요약 파일에서 제목을 추출한다.
/// YAML 프론트매터 title 필드 → 첫 번째 H1 → work_id 순으로 폴백한다.
pub(super) fn extract_summary_title(content: &str, work_id: &str) -> String {
    archive::extract_summary_title(content, work_id)
}

/// ANTHROPIC_API_KEY 가 없을 때 사용하는 템플릿 기반 요약본을 생성한다.
pub(super) fn build_template_summary(
    work_id: &str,
    task_title: &str,
    history_files: &[(String, String)],
) -> String {
    archive::build_template_summary(work_id, task_title, history_files)
}

/// Claude API (claude-haiku-4-5)를 이용해 사이클 요약을 생성한다.
/// ANTHROPIC_API_KEY 환경변수가 필요하며 실패 시 Err를 반환한다.
pub(super) async fn summarize_with_claude_api(
    api_key: &str,
    combined_content: &str,
    task_title: &str,
    work_id: &str,
) -> Result<String, String> {
    let client = reqwest::Client::new();

    let prompt = format!(
        "다음은 AI 에이전트 사이클(work_id: {work_id})의 PLAN · WORK · REVIEW 기록입니다.\n\
         태스크: {task_title}\n\n\
         ---\n{combined_content}\n---\n\n\
         위 기록을 CEO가 읽는 업무 보고서 형식으로 요약하세요.\n\
         독자는 개발자가 아닌 경영자이므로, 기술 용어를 최소화하고 비즈니스 관점에서 쉽게 작성하세요.\n\
         각 섹션은 2~4문장으로 제한하고 한국어로 작성하세요.\n\n\
         ## 한 줄 요약\n(이번 작업을 한 문장으로 표현. 핵심 성과를 담아 임팩트 있게)\n\n\
         ## 달성한 성과\n(구체적으로 무엇을 완성했는가. 수치나 결과물이 있으면 포함)\n\n\
         ## 비즈니스 의미\n(이 성과가 회사/프로젝트에 왜 중요한가. 어떤 가치를 만드는가)\n\n\
         ## 주요 결정 사항\n(진행 중 중요한 선택이 있었다면 무엇을 왜 선택했는가)\n\n\
         ## 어려웠던 점\n(주요 도전 과제와 어떻게 해결했는가. 없으면 '특이사항 없음')\n\n\
         ## 다음 권장 행동\n(이 작업을 기반으로 CEO가 다음에 지시하면 좋을 사항)"
    );

    let body = serde_json::json!({
        "model": "claude-haiku-4-5-20251001",
        "max_tokens": 1024,
        "messages": [{"role": "user", "content": prompt}]
    });

    let response = client
        .post("https://api.anthropic.com/v1/messages")
        .header("x-api-key", api_key)
        .header("anthropic-version", "2023-06-01")
        .header("content-type", "application/json")
        .json(&body)
        .timeout(std::time::Duration::from_secs(30))
        .send()
        .await
        .map_err(|e| format!("HTTP 오류: {e}"))?;

    if !response.status().is_success() {
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
        let preview = truncate_with_ellipsis(&text, 300);
        return Err(format!("API {status}: {preview}"));
    }

    let json: serde_json::Value = response
        .json()
        .await
        .map_err(|e| format!("응답 파싱 오류: {e}"))?;

    let text = json["content"][0]["text"]
        .as_str()
        .ok_or_else(|| "응답에 text 필드 없음".to_string())?
        .to_string();

    let now = Utc::now();
    let date = now.format("%Y-%m-%d").to_string();
    let quoted_title = serde_json::to_string(task_title).unwrap_or_else(|_| "\"\"".to_string());
    let markdown = format!(
        "---\ndate: \"{date}\"\nwork_id: \"{work_id}\"\ntitle: {title}\ntags:\n  - cycle-summary\n---\n\n\
         # Cycle Summary: {task_title}\n\n{text}\n",
        title = quoted_title,
    );

    Ok(markdown)
}

/// `claude -p "<prompt>"` CLI를 subprocess로 실행해 요약을 생성한다.
/// ANTHROPIC_API_KEY 없이 claude CLI 인증만으로 AI 요약이 가능하도록 한다.
pub(super) async fn summarize_with_claude_cli(
    combined_content: &str,
    task_title: &str,
    work_id: &str,
) -> Result<String, String> {
    use super::runtime_environment;

    // claude 바이너리 탐색 (PATH 우선, 공통 설치 경로 폴백)
    let claude_bin = runtime_environment::find_binary_in_path("claude")
        .or_else(|| {
            let candidates = [
                PathBuf::from("/Users")
                    .join(std::env::var("USER").unwrap_or_default())
                    .join(".local/bin/claude"),
                PathBuf::from("/usr/local/bin/claude"),
                PathBuf::from("/opt/homebrew/bin/claude"),
            ];
            candidates
                .into_iter()
                .find(|p| runtime_environment::is_executable_file(p))
        })
        .ok_or_else(|| "claude CLI를 찾을 수 없습니다.".to_string())?;

    let prompt = format!(
        "다음은 AI 에이전트 사이클(work_id: {work_id})의 PLAN · WORK · REVIEW 기록입니다.\n\
         태스크: {task_title}\n\n\
         ---\n{combined_content}\n---\n\n\
         위 기록을 CEO가 읽는 업무 보고서 형식으로 한국어로 요약하세요.\n\
         독자는 개발자가 아닌 경영자이므로 기술 용어를 최소화하고 비즈니스 관점으로 작성하세요.\n\
         각 섹션은 2~4문장으로 제한하세요.\n\n\
         ## 한 줄 요약\n(이번 작업을 한 문장으로. 핵심 성과를 담아 임팩트 있게)\n\n\
         ## 달성한 성과\n(구체적으로 무엇을 완성했는가. 수치나 결과물 포함)\n\n\
         ## 비즈니스 의미\n(왜 중요한가. 어떤 가치를 만드는가)\n\n\
         ## 주요 결정 사항\n(중요한 기술적 선택과 이유)\n\n\
         ## 어려웠던 점\n(주요 도전과 해결 방법. 없으면 '특이사항 없음')\n\n\
         ## 다음 권장 행동\n(CEO가 다음에 지시하면 좋을 사항)"
    );

    let output = tokio::process::Command::new(&claude_bin)
        .args(["-p", "--dangerously-skip-permissions", &prompt])
        .output()
        .await
        .map_err(|e| format!("claude CLI 실행 실패: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "claude CLI 종료코드 {}: {}",
            output.status.code().unwrap_or(-1),
            truncate_with_ellipsis(stderr.trim(), 200)
        ));
    }

    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if text.is_empty() {
        return Err("claude CLI 출력이 비어있습니다.".to_string());
    }

    let now = Utc::now();
    let date = now.format("%Y-%m-%d").to_string();
    let quoted_title = serde_json::to_string(task_title).unwrap_or_else(|_| "\"\"".to_string());
    let markdown = format!(
        "---\ndate: \"{date}\"\nwork_id: \"{work_id}\"\ntitle: {title}\ntags:\n  - cycle-summary\n---\n\n\
         # Cycle Summary: {task_title}\n\n{text}\n",
        title = quoted_title,
    );

    Ok(markdown)
}

// ---------------------------------------------------------------------------
// RAG reindexing queue
// ---------------------------------------------------------------------------

pub(super) fn history_reindex_queue_store(
) -> &'static Mutex<HashMap<String, HistoryReindexQueueState>> {
    HISTORY_REINDEX_QUEUE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub(super) fn rag_reindex_queue_store() -> &'static Mutex<RagReindexQueueState> {
    RAG_REINDEX_QUEUE.get_or_init(|| Mutex::new(RagReindexQueueState::default()))
}

pub(super) fn rag_reindex_queue_key(workdir: &str, domain: Option<&str>) -> String {
    format!("{workdir}::{}", domain.unwrap_or("all"))
}

pub(super) async fn dispatch_rag_reindex(args: RagReindexDispatchArgs) {
    let queue_key = rag_reindex_queue_key(&args.workdir_display, args.domain.as_deref());
    let (start_worker, pending_count) = {
        let mut queue = rag_reindex_queue_store().lock().await;
        let already_queued = queue.queued_jobs.contains_key(&queue_key);
        queue.queued_jobs.insert(queue_key.clone(), args.clone());
        if !already_queued {
            queue.queued_keys.push_back(queue_key);
        }
        let pending = queue.queued_keys.len();
        if queue.running {
            (false, pending)
        } else {
            queue.running = true;
            (true, pending)
        }
    };

    if !start_worker {
        let domain_label = args.domain.as_deref().unwrap_or("all");
        push_log_message(
            &args.push_tx,
            &args.workdir_display,
            "stdout",
            &format!("[rag-reindex] 큐 등록: domain={domain_label}, pending={pending_count}"),
        );
        return;
    }

    tokio::spawn(async move {
        loop {
            let next_job = {
                let mut queue = rag_reindex_queue_store().lock().await;
                match queue.queued_keys.pop_front() {
                    Some(key) => queue.queued_jobs.remove(&key),
                    None => {
                        queue.running = false;
                        None
                    }
                }
            };

            let Some(job) = next_job else {
                break;
            };

            run_rag_reindex_job(job).await;
        }
    });
}

pub(super) async fn run_rag_reindex_job(args: RagReindexDispatchArgs) {
    let RagReindexDispatchArgs {
        rag_engine_root,
        uv_binary_arg,
        workdir,
        workdir_display,
        domain,
        push_tx,
    } = args;

    let rag_data_dir = workdir.join(".agentCompany").join("rag-engine-data");
    let rag_docs_root = workdir.join(".agentCompany").join("knowledge-base");
    if let Err(error) = fs::create_dir_all(&rag_data_dir).await {
        warn!(
            "rag reindex skipped (mkdir failed): workdir={}, error={}",
            workdir_display, error
        );
        return;
    }
    if !rag_docs_root.exists() {
        warn!(
            "rag reindex skipped (kb root missing): workdir={}, kbRoot={}",
            workdir_display,
            rag_docs_root.to_string_lossy()
        );
        return;
    }

    let project_arg = rag_engine_root.to_string_lossy().to_string();
    let cli_path = rag_engine_root.join("cli.py");
    let cli_arg = cli_path.to_string_lossy().to_string();
    let rag_data_arg = rag_data_dir.to_string_lossy().to_string();
    let rag_docs_arg = rag_docs_root.to_string_lossy().to_string();
    let domain_label = domain.as_deref().unwrap_or("all");
    let reindex_mode = resolve_rag_reindex_mode_runtime();
    let mode_label = reindex_mode.as_str();

    push_log_message(
        &push_tx,
        &workdir_display,
        "stdout",
        &format!("[rag-reindex] 시작: domain={domain_label}, mode={mode_label}"),
    );

    // .venv가 없으면 uv 의존성 설치 구간이므로 사용자에게 알린다.
    let needs_bootstrap = !rag_engine_root.join(".venv").exists();
    if needs_bootstrap {
        if reindex_mode.requires_local_extra() {
            push_log_message(
                &push_tx,
                &workdir_display,
                "stdout",
                "RAG 로컬 임베딩(sentence-transformers) 설치 중... 처음 실행 시 수분이 걸릴 수 있습니다.",
            );
        } else {
            push_log_message(
                &push_tx,
                &workdir_display,
                "stdout",
                "RAG 기본 의존성 설치 중... 잠시 후 sparse(BM25) 재인덱싱을 시작합니다.",
            );
        }
    }

    let mut command = Command::new(&uv_binary_arg);
    command.arg("run").arg("--project").arg(&project_arg);
    if reindex_mode.requires_local_extra() {
        command.arg("--extra").arg("local");
    }
    command
        .arg(&cli_arg)
        .arg("ingest")
        .arg("--mode")
        .arg(mode_label);
    if let Some(domain_name) = domain.as_ref() {
        command.arg("--domain").arg(domain_name);
    }

    let mut child = match command
        .env("RAG_ENGINE_DATA_DIR", &rag_data_arg)
        .env("RAG_ENGINE_KB_ROOT", &rag_docs_arg)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(error) => {
            warn!(
                "rag reindex failed (uv spawn): workdir={}, domain={}, error={}",
                workdir_display, domain_label, error
            );
            push_log_message(
                &push_tx,
                &workdir_display,
                "stderr",
                &format!("[rag-reindex] 실행 실패: {}", error),
            );
            if needs_bootstrap {
                if reindex_mode.requires_local_extra() {
                    push_log_message(
                        &push_tx,
                        &workdir_display,
                        "stderr",
                        "RAG 로컬 임베딩 설치 실패. GEMINI_API_KEY 또는 OPENAI_API_KEY를 설정하면 클라우드 임베딩을 사용할 수 있습니다.",
                    );
                } else {
                    push_log_message(
                        &push_tx,
                        &workdir_display,
                        "stderr",
                        "RAG 기본 의존성 설치 실패. uv 환경을 확인해 주세요.",
                    );
                }
            }
            return;
        }
    };

    let stdout_task = child.stdout.take().map(|stdout| {
        let push_tx = push_tx.clone();
        let workdir = workdir_display.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            loop {
                match lines.next_line().await {
                    Ok(Some(line)) => {
                        let trimmed = line.trim();
                        if trimmed.is_empty() || !should_emit_rag_progress_line(trimmed) {
                            continue;
                        }
                        push_log_message(
                            &push_tx,
                            &workdir,
                            "stdout",
                            &format!("[rag-reindex] {}", truncate_with_ellipsis(trimmed, 240)),
                        );
                    }
                    Ok(None) => break,
                    Err(error) => {
                        push_log_message(
                            &push_tx,
                            &workdir,
                            "stderr",
                            &format!("[rag-reindex] stdout 읽기 실패: {}", error),
                        );
                        break;
                    }
                }
            }
        })
    });

    let stderr_task = child.stderr.take().map(|stderr| {
        let push_tx = push_tx.clone();
        let workdir = workdir_display.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            let mut tail = Vec::<String>::new();

            loop {
                match lines.next_line().await {
                    Ok(Some(line)) => {
                        let trimmed = line.trim();
                        if trimmed.is_empty() {
                            continue;
                        }

                        if tail.len() >= 30 {
                            let _ = tail.remove(0);
                        }
                        tail.push(trimmed.to_string());

                        if !should_emit_rag_progress_line(trimmed) {
                            continue;
                        }
                        push_log_message(
                            &push_tx,
                            &workdir,
                            "stderr",
                            &format!("[rag-reindex] {}", truncate_with_ellipsis(trimmed, 240)),
                        );
                    }
                    Ok(None) => break,
                    Err(error) => {
                        push_log_message(
                            &push_tx,
                            &workdir,
                            "stderr",
                            &format!("[rag-reindex] stderr 읽기 실패: {}", error),
                        );
                        break;
                    }
                }
            }

            tail
        })
    });

    let status = match child.wait().await {
        Ok(value) => value,
        Err(error) => {
            warn!(
                "rag reindex failed (wait): workdir={}, domain={}, error={}",
                workdir_display, domain_label, error
            );
            push_log_message(
                &push_tx,
                &workdir_display,
                "stderr",
                &format!("[rag-reindex] 실행 대기 실패: {}", error),
            );
            if needs_bootstrap {
                if reindex_mode.requires_local_extra() {
                    push_log_message(
                        &push_tx,
                        &workdir_display,
                        "stderr",
                        "RAG 로컬 임베딩 설치 실패. GEMINI_API_KEY 또는 OPENAI_API_KEY를 설정하면 클라우드 임베딩을 사용할 수 있습니다.",
                    );
                } else {
                    push_log_message(
                        &push_tx,
                        &workdir_display,
                        "stderr",
                        "RAG 기본 의존성 설치 실패. uv 환경을 확인해 주세요.",
                    );
                }
            }
            return;
        }
    };

    if let Some(task) = stdout_task {
        let _ = task.await;
    }
    let stderr_tail = match stderr_task {
        Some(task) => task.await.unwrap_or_default(),
        None => vec![],
    };

    if status.success() {
        info!(
            "rag reindex completed: workdir={}, dataDir={}, kbRoot={}, domain={}, mode={}",
            workdir_display, rag_data_arg, rag_docs_arg, domain_label, mode_label
        );
        push_log_message(
            &push_tx,
            &workdir_display,
            "stdout",
            &format!("[rag-reindex] 완료: domain={domain_label}, mode={mode_label}"),
        );
        if needs_bootstrap {
            if reindex_mode.requires_local_extra() {
                push_log_message(
                    &push_tx,
                    &workdir_display,
                    "stdout",
                    "RAG 로컬 임베딩 설치 완료. RAG 검색이 활성화되었습니다.",
                );
            } else {
                push_log_message(
                    &push_tx,
                    &workdir_display,
                    "stdout",
                    "RAG 기본 의존성 설치 완료. sparse(BM25) 재인덱싱이 활성화되었습니다.",
                );
            }
        }
        return;
    }

    let status_detail = format_exit_status_detail(&status);
    let stderr_summary = stderr_tail
        .iter()
        .rev()
        .find(|line| !line.trim().is_empty())
        .map(|line| truncate_with_ellipsis(line, 240))
        .unwrap_or_else(|| status_detail.clone());
    warn!(
        "rag reindex failed: workdir={}, domain={}, mode={}, status={}, stderr={}",
        workdir_display, domain_label, mode_label, status, stderr_summary
    );
    push_log_message(
        &push_tx,
        &workdir_display,
        "stderr",
        &format!(
            "[rag-reindex] 실패: mode={}, status={}, detail={}",
            mode_label, status_detail, stderr_summary
        ),
    );
    if needs_bootstrap {
        if reindex_mode.requires_local_extra() {
            push_log_message(
                &push_tx,
                &workdir_display,
                "stderr",
                "RAG 로컬 임베딩 설치 실패. GEMINI_API_KEY 또는 OPENAI_API_KEY를 설정하면 클라우드 임베딩을 사용할 수 있습니다.",
            );
        } else {
            push_log_message(
                &push_tx,
                &workdir_display,
                "stderr",
                "RAG 기본 의존성 설치 실패. uv 환경을 확인해 주세요.",
            );
        }
    }
}

// ---------------------------------------------------------------------------
// History reindex dispatch
// ---------------------------------------------------------------------------

pub(super) async fn dispatch_history_reindex(args: HistoryReindexDispatchArgs) {
    let workdir_key = runtime_workdir_key(&args.workdir);
    {
        let mut queue = history_reindex_queue_store().lock().await;
        let entry = queue.entry(workdir_key.clone()).or_default();
        if entry.running {
            entry.queued = true;
            let queued_msg = format!(
                "[history-reindex] 실행 중인 작업에 재요청 큐잉: trigger={}",
                args.trigger
            );
            push_stdout(&args.logs, queued_msg.clone()).await;
            push_log_message(&args.push_tx, &args.workdir_string, "stdout", &queued_msg);
            return;
        }
        entry.running = true;
        entry.queued = false;
    }

    let history_reindex_args = args.clone();
    tokio::spawn(async move {
        let workdir_key = runtime_workdir_key(&history_reindex_args.workdir);
        let mut attempt = 0usize;
        loop {
            attempt += 1;
            let started_at = Instant::now();
            let start_msg = format!(
                "[history-reindex] 시작: trigger={}, attempt={}",
                history_reindex_args.trigger, attempt
            );
            push_stdout(&history_reindex_args.logs, start_msg.clone()).await;
            push_log_message(
                &history_reindex_args.push_tx,
                &history_reindex_args.workdir_string,
                "stdout",
                &start_msg,
            );

            match reindex_rag_history_domain(
                history_reindex_args.rag_engine_root.as_ref(),
                &history_reindex_args.workdir,
                &history_reindex_args.company_dir,
            )
            .await
            {
                Ok(summary) => {
                    let msg = format!(
                        "[history-reindex] 완료 ({}ms): {}",
                        started_at.elapsed().as_millis(),
                        summary
                    );
                    push_stdout(&history_reindex_args.logs, msg.clone()).await;
                    push_log_message(
                        &history_reindex_args.push_tx,
                        &history_reindex_args.workdir_string,
                        "stdout",
                        &msg,
                    );
                }
                Err(err) => {
                    let msg = format!(
                        "[history-reindex] 실패(비차단, {}ms): {}",
                        started_at.elapsed().as_millis(),
                        err
                    );
                    push_stderr(&history_reindex_args.logs, msg.clone()).await;
                    push_log_message(
                        &history_reindex_args.push_tx,
                        &history_reindex_args.workdir_string,
                        "stderr",
                        &msg,
                    );
                }
            }

            let rerun = {
                let mut queue = history_reindex_queue_store().lock().await;
                match queue.get_mut(&workdir_key) {
                    Some(entry) => {
                        if entry.queued {
                            entry.queued = false;
                            true
                        } else {
                            entry.running = false;
                            false
                        }
                    }
                    None => false,
                }
            };

            if rerun {
                let msg = "[history-reindex] 대기 중인 재요청 감지, 즉시 재실행".to_string();
                push_stdout(&history_reindex_args.logs, msg.clone()).await;
                push_log_message(
                    &history_reindex_args.push_tx,
                    &history_reindex_args.workdir_string,
                    "stdout",
                    &msg,
                );
                continue;
            }

            let mut queue = history_reindex_queue_store().lock().await;
            if queue
                .get(&workdir_key)
                .is_some_and(|entry| !entry.running && !entry.queued)
            {
                queue.remove(&workdir_key);
            }
            break;
        }
    });
}

// ---------------------------------------------------------------------------
// Review completion
// ---------------------------------------------------------------------------

/// Phase 50: REVIEW 달성도 점수 로드 헬퍼.
/// {workdir}/.agentCompany/work/{work_id}/review/{agent_id}/review-report.md 를 검색해
/// `parse_review_completion_pct()` 결과를 0-100% 정수로 반환한다.
pub(super) async fn load_review_completion_pct(
    workdir: &std::path::Path,
    work_id: &str,
) -> Option<u32> {
    let review_base = workdir
        .join(".agentCompany")
        .join("work")
        .join(work_id)
        .join("review");

    let mut entries = fs::read_dir(&review_base).await.ok()?;
    while let Ok(Some(entry)) = entries.next_entry().await {
        if !entry.file_type().await.map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        let review_output_dir = entry.path();
        if let Some((achieved, total)) =
            quality_scoring::parse_review_completion_pct(&review_output_dir).await
        {
            if total > 0 {
                return Some((achieved * 100 / total) as u32);
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Cycle summary generation
// ---------------------------------------------------------------------------

/// CYCLE_END 이후 백그라운드에서 호출되어 사이클 요약본을 생성·저장·RAG 재인덱스한다.
pub(super) async fn generate_cycle_summary(args: CycleSummaryArgs) {
    let CycleSummaryArgs {
        workdir,
        work_id,
        task_title,
        rag_engine_root,
        push_tx,
        workdir_string,
        logs,
        company_dir,
    } = args;

    let msg = format!("[cycle-summary] {} 요약 생성 중...", work_id);
    push_log_message(&push_tx, &workdir_string, "stdout", &msg);
    set_cycle_report_progress(
        &workdir,
        &work_id,
        "collecting-history",
        "히스토리 기록을 수집하는 중입니다.",
    )
    .await;

    // 1. 해당 work_id의 history 파일 수집
    let history_files = collect_history_files_for_work(&workdir, &work_id).await;
    if history_files.is_empty() {
        set_cycle_report_progress(
            &workdir,
            &work_id,
            "failed",
            "히스토리 기록이 없어 보고서를 생성할 수 없습니다.",
        )
        .await;
        push_log_message(
            &push_tx,
            &workdir_string,
            "stderr",
            &format!("[cycle-summary] {} history 파일 없음, 요약 건너뜀", work_id),
        );
        return;
    }

    // 2. 내용 합치기 (API 입력 크기 제한)
    const MAX_COMBINED_CHARS: usize = 8_000;
    const MAX_PER_FILE_CHARS: usize = 3_000;
    let mut combined = String::new();
    for (name, content) in &history_files {
        // UTF-8 멀티바이트 경계를 깨지 않도록 문자 단위로 잘라 panic을 방지한다.
        let excerpt = truncate_with_ellipsis(content, MAX_PER_FILE_CHARS);
        combined.push_str(&format!("## {name}\n\n{excerpt}\n\n---\n\n"));
        if combined.len() >= MAX_COMBINED_CHARS {
            break;
        }
    }

    // 3. 요약 생성: ANTHROPIC_API_KEY → claude CLI → 템플릿 순으로 시도한다.
    set_cycle_report_progress(
        &workdir,
        &work_id,
        "generating-summary",
        "보고서 본문을 생성하는 중입니다.",
    )
    .await;
    let summary_content = 'summary: {
        // 3-a. ANTHROPIC_API_KEY 직접 호출
        if let Ok(api_key) = std::env::var("ANTHROPIC_API_KEY")
            && !api_key.trim().is_empty()
        {
            match summarize_with_claude_api(&api_key, &combined, &task_title, &work_id).await {
                Ok(content) => {
                    push_log_message(
                        &push_tx,
                        &workdir_string,
                        "stdout",
                        &format!("[cycle-summary] Claude API 요약 완료: {}", work_id),
                    );
                    break 'summary content;
                }
                Err(err) => {
                    push_log_message(
                        &push_tx,
                        &workdir_string,
                        "stderr",
                        &format!("[cycle-summary] Claude API 실패, CLI 시도: {}", err),
                    );
                }
            }
        }

        // 3-b. claude CLI (API 키 없어도 CLI 인증으로 동작)
        match summarize_with_claude_cli(&combined, &task_title, &work_id).await {
            Ok(content) => {
                push_log_message(
                    &push_tx,
                    &workdir_string,
                    "stdout",
                    &format!("[cycle-summary] Claude CLI 요약 완료: {}", work_id),
                );
                break 'summary content;
            }
            Err(err) => {
                push_log_message(
                    &push_tx,
                    &workdir_string,
                    "stderr",
                    &format!("[cycle-summary] Claude CLI 실패, 템플릿 사용: {}", err),
                );
            }
        }

        // 3-c. 템플릿 폴백
        build_template_summary(&work_id, &task_title, &history_files)
    };

    // 4. summaries/ 에 저장
    let summaries_dir = workdir
        .join(".agentCompany")
        .join("knowledge-base")
        .join("history")
        .join("summaries");

    set_cycle_report_progress(
        &workdir,
        &work_id,
        "saving-summary",
        "보고서를 저장하는 중입니다.",
    )
    .await;
    if let Err(err) = fs::create_dir_all(&summaries_dir).await {
        set_cycle_report_progress(
            &workdir,
            &work_id,
            "failed",
            "보고서 저장 디렉터리 생성에 실패했습니다.",
        )
        .await;
        push_log_message(
            &push_tx,
            &workdir_string,
            "stderr",
            &format!("[cycle-summary] 디렉터리 생성 실패: {}", err),
        );
        return;
    }

    let timestamp_slug = Utc::now().format("%Y%m%d-%H%M%S%3f").to_string();
    let file_name = format!("{}-{}-summary.md", timestamp_slug, work_id);
    let summary_path = summaries_dir.join(&file_name);

    if let Err(err) = fs::write(&summary_path, &summary_content).await {
        set_cycle_report_progress(&workdir, &work_id, "failed", "보고서 저장에 실패했습니다.")
            .await;
        push_log_message(
            &push_tx,
            &workdir_string,
            "stderr",
            &format!("[cycle-summary] 저장 실패: {}", err),
        );
        return;
    }

    let saved_msg = format!(
        "[cycle-summary] 저장 완료: .agentCompany/knowledge-base/history/summaries/{}",
        file_name
    );
    push_stdout(&logs, saved_msg.clone()).await;
    push_log_message(&push_tx, &workdir_string, "stdout", &saved_msg);
    set_cycle_report_progress(&workdir, &work_id, "completed", "보고서가 생성되었습니다.").await;

    // 5. history RAG 재인덱싱은 백그라운드 큐로 넘긴다 (보고서 노출을 블로킹하지 않음).
    let reindex_queued = "[cycle-summary] history RAG 재인덱싱을 백그라운드 큐에 등록했습니다.";
    push_stdout(&logs, reindex_queued.to_string()).await;
    push_log_message(&push_tx, &workdir_string, "stdout", reindex_queued);
    dispatch_history_reindex(HistoryReindexDispatchArgs {
        rag_engine_root,
        workdir,
        company_dir,
        workdir_string,
        push_tx,
        logs,
        trigger: format!("cycle-summary:{work_id}"),
    })
    .await;
}
