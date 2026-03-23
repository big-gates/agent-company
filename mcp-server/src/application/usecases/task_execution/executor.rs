use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::{Notify, broadcast};

use crate::application::ports::model_provider::ModelProvider;
use crate::application::ports::tool_provider::ToolProvider;
use crate::domain::project::entities::{Agent, Department};
use crate::domain::project::episode::{
    AgentMemory, LearningInsight, TrajectoryEvent, TrajectoryEventType,
};
use crate::domain::project::shared_context::SharedContext;
use crate::domain::project::task::{Task, TaskResult};
use chrono::Utc;

use super::prompt_builder;

/// Maximum stdout/stderr bytes to accumulate (50 KB).
const MAX_OUTPUT_BYTES: usize = 50 * 1024;

/// Maximum number of file paths to extract from output.
const MAX_EXTRACTED_FILES: usize = 50;

/// Default execution timeout in seconds if the department doesn't specify one.
const DEFAULT_TIMEOUT_SEC: u64 = 600;

/// Minimum interval between `task:activity` WS events (seconds).
const ACTIVITY_INTERVAL_SECS: u64 = 3;

/// The outcome of a task execution — either completed or paused because
/// the agent asked a clarification question.
pub(crate) enum ExecutionOutcome {
    Completed(TaskResult),
    QuestionDetected {
        question: String,
        options: Vec<String>,
        partial_output: String,
        files_changed: Vec<String>,
        duration_sec: u64,
    },
}

// ---------------------------------------------------------------------------
// TaskExecutor
// ---------------------------------------------------------------------------

pub(crate) struct TaskExecutor {
    project_name: String,
    #[allow(dead_code)]
    base_dir: PathBuf,
}

impl TaskExecutor {
    pub(crate) fn new(project_name: String, base_dir: PathBuf) -> Self {
        Self {
            project_name,
            base_dir,
        }
    }

    /// Execute a task by spawning the appropriate agent CLI and streaming
    /// output lines through `push_tx`.
    ///
    /// If `provider` is supplied, it is used for execution via the
    /// `ModelProvider::execute_streaming` abstraction. Otherwise, falls back
    /// to direct CLI spawn (legacy path, kept for backward compatibility).
    pub(crate) async fn execute_task(
        &self,
        task: &Task,
        agent: &Agent,
        dept: &Department,
        pending_contexts: &[SharedContext],
        push_tx: &broadcast::Sender<String>,
        project_id: &str,
        dept_id: &str,
        agent_id: &str,
        memory: Option<&AgentMemory>,
        autonomy_level: u8,
        insights: &[LearningInsight],
        cancel: Arc<Notify>,
        task_prompt_override: Option<&str>,
        model_override: Option<String>,
        provider: Option<Arc<dyn ModelProvider>>,
        tool_provider: Option<Arc<dyn ToolProvider>>,
    ) -> Result<ExecutionOutcome> {
        // F-1: tool_provider wired for future direct tool execution
        let _ = tool_provider;
        let start = Instant::now();

        // 1. Build prompts
        let system_prompt = prompt_builder::build_system_prompt(
            agent,
            dept,
            &self.project_name,
            None,
            memory,
            autonomy_level,
            insights,
        );
        let mut task_prompt = match task_prompt_override {
            Some(override_prompt) => override_prompt.to_string(),
            None => prompt_builder::build_task_prompt(task, pending_contexts, &[], None, insights),
        };

        // Inject code context if department has code search enabled
        let code_ctx = prompt_builder::build_code_context_section(
            &task.description,
            dept.settings.enable_code_search,
        )
        .await;
        if !code_ctx.is_empty() {
            task_prompt.push_str(&code_ctx);
        }

        let cli_args = prompt_builder::build_cli_args(
            agent,
            &system_prompt,
            &task_prompt,
            model_override.as_deref(),
        );
        let binary = prompt_builder::agent_type_to_binary(&agent.agent_type);

        let provider_name = provider
            .as_ref()
            .map(|p| p.provider_name().to_string())
            .unwrap_or_else(|| format!("{}-direct", binary));

        tracing::info!(
            task_id = %task.id,
            agent_id = %agent.id,
            provider = %provider_name,
            dept = %dept.name,
            "Executing task via provider"
        );

        // 2–5. Execute via provider or direct spawn
        let (stdout_lines, stderr_lines, trajectory, exit_success) = if let Some(prov) = provider {
            // --- Provider-based execution path ---
            let tx_out = push_tx.clone();
            let task_id_out = task.id.clone();
            let project_id_out = project_id.to_string();
            let dept_id_out = dept_id.to_string();
            let agent_id_out = agent_id.to_string();
            let agent_name_out = agent.name.clone();

            // Shared state for the streaming callback
            let collected_lines = Arc::new(tokio::sync::Mutex::new(Vec::<String>::new()));
            let collected_trajectory =
                Arc::new(tokio::sync::Mutex::new(Vec::<TrajectoryEvent>::new()));
            let total_bytes = Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let last_activity = Arc::new(tokio::sync::Mutex::new(
                Instant::now() - Duration::from_secs(ACTIVITY_INTERVAL_SECS),
            ));

            let cl = collected_lines.clone();
            let ct = collected_trajectory.clone();
            let tb = total_bytes.clone();
            let la = last_activity.clone();

            let on_stdout = Box::new(move |line: &str| {
                let bytes = tb.fetch_add(line.len(), std::sync::atomic::Ordering::Relaxed);
                if bytes >= MAX_OUTPUT_BYTES {
                    return;
                }
                // Broadcast raw line
                let msg = serde_json::json!({
                    "type": "agent:stdout",
                    "projectId": project_id_out,
                    "departmentId": dept_id_out,
                    "taskId": task_id_out,
                    "agentId": agent_id_out,
                    "line": line,
                });
                let _ = tx_out.send(msg.to_string());

                // Classify activity
                if let Some(activity) = classify_activity_line(line) {
                    // We can't await in a sync closure, so we use try_lock for rate limiting
                    let should_emit = la.try_lock().map_or(false, |mut guard| {
                        if guard.elapsed() >= Duration::from_secs(ACTIVITY_INTERVAL_SECS) {
                            *guard = Instant::now();
                            true
                        } else {
                            false
                        }
                    });
                    if should_emit {
                        let activity_msg = serde_json::json!({
                            "type": "task:activity",
                            "projectId": &project_id_out,
                            "departmentId": &dept_id_out,
                            "taskId": &task_id_out,
                            "agentId": &agent_id_out,
                            "agentName": &agent_name_out,
                            "activity": activity.kind,
                            "message": &activity.message,
                        });
                        let _ = tx_out.send(activity_msg.to_string());
                    }

                    let event_type = match activity.kind {
                        "file" => TrajectoryEventType::FileWrite,
                        "action" => TrajectoryEventType::CommandExecute,
                        _ => TrajectoryEventType::Thinking,
                    };
                    if let Ok(mut traj) = ct.try_lock() {
                        traj.push(TrajectoryEvent {
                            event_type,
                            detail: activity.message,
                            timestamp: Utc::now(),
                        });
                    }
                }

                if let Ok(mut lines) = cl.try_lock() {
                    lines.push(line.to_string());
                }
            });

            let workdir_str = dept.workdir.to_string_lossy().to_string();
            let timeout_sec = dept.settings.execution_timeout_sec;
            let timeout_secs = if timeout_sec > 0 {
                timeout_sec
            } else {
                DEFAULT_TIMEOUT_SEC
            };

            let exec_future = prov.execute_streaming(
                &task_prompt,
                &system_prompt,
                model_override.as_deref(),
                &cli_args,
                &workdir_str,
                on_stdout,
            );

            let result = if timeout_sec == 0 {
                tokio::select! {
                    r = exec_future => r,
                    _ = cancel.notified() => {
                        anyhow::bail!("Task {} cancelled by user", task.id);
                    }
                }
            } else {
                tokio::select! {
                    r = exec_future => r,
                    _ = tokio::time::sleep(Duration::from_secs(timeout_secs)) => {
                        anyhow::bail!("Task {} timed out after {}s", task.id, timeout_secs);
                    }
                    _ = cancel.notified() => {
                        anyhow::bail!("Task {} cancelled by user", task.id);
                    }
                }
            };

            let (prov_stdout, prov_stderr, success) = result?;

            // Merge provider-returned lines with callback-collected lines
            let mut final_lines = collected_lines.lock().await.clone();
            if final_lines.is_empty() {
                final_lines = prov_stdout;
            }
            let traj = collected_trajectory.lock().await.clone();

            (final_lines, prov_stderr, traj, success)
        } else {
            // --- Legacy direct CLI spawn path ---
            let mut child = Command::new(binary)
                .args(&cli_args)
                .current_dir(&dept.workdir)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::piped())
                .spawn()
                .with_context(|| format!("Failed to spawn {} for task {}", binary, task.id))?;

            let stdout = child
                .stdout
                .take()
                .with_context(|| "Failed to capture stdout")?;
            let stderr = child
                .stderr
                .take()
                .with_context(|| "Failed to capture stderr")?;

            // Spawn stdout reader
            let tx_out = push_tx.clone();
            let task_id_out = task.id.clone();
            let project_id_out = project_id.to_string();
            let dept_id_out = dept_id.to_string();
            let agent_id_out = agent_id.to_string();
            let agent_name_out = agent.name.clone();
            let stdout_handle = tokio::spawn(async move {
                let mut reader = BufReader::new(stdout).lines();
                let mut lines: Vec<String> = Vec::new();
                let mut trajectory: Vec<TrajectoryEvent> = Vec::new();
                let mut total_bytes: usize = 0;
                let mut last_activity =
                    Instant::now() - Duration::from_secs(ACTIVITY_INTERVAL_SECS);
                loop {
                    match reader.next_line().await {
                        Ok(Some(line)) => {
                            if total_bytes < MAX_OUTPUT_BYTES {
                                total_bytes += line.len();
                                let msg = serde_json::json!({
                                    "type": "agent:stdout",
                                    "projectId": project_id_out,
                                    "departmentId": dept_id_out,
                                    "taskId": task_id_out,
                                    "agentId": agent_id_out,
                                    "line": line,
                                });
                                let _ = tx_out.send(msg.to_string());

                                if let Some(activity) = classify_activity_line(&line) {
                                    if last_activity.elapsed()
                                        >= Duration::from_secs(ACTIVITY_INTERVAL_SECS)
                                    {
                                        let activity_msg = serde_json::json!({
                                            "type": "task:activity",
                                            "projectId": project_id_out,
                                            "departmentId": dept_id_out,
                                            "taskId": task_id_out,
                                            "agentId": agent_id_out,
                                            "agentName": agent_name_out,
                                            "activity": activity.kind,
                                            "message": activity.message,
                                        });
                                        let _ = tx_out.send(activity_msg.to_string());
                                        last_activity = Instant::now();
                                    }

                                    let event_type = match activity.kind {
                                        "file" => TrajectoryEventType::FileWrite,
                                        "action" => TrajectoryEventType::CommandExecute,
                                        "thinking" => TrajectoryEventType::Thinking,
                                        _ => TrajectoryEventType::Thinking,
                                    };
                                    trajectory.push(TrajectoryEvent {
                                        event_type,
                                        detail: activity.message,
                                        timestamp: Utc::now(),
                                    });
                                }

                                lines.push(line);
                            }
                        }
                        Ok(None) => break,
                        Err(e) => {
                            tracing::warn!(
                                task_id = %task_id_out,
                                error = %e,
                                "Error reading stdout"
                            );
                            break;
                        }
                    }
                }
                (lines, trajectory)
            });

            // Spawn stderr reader
            let tx_err = push_tx.clone();
            let task_id_err = task.id.clone();
            let project_id_err = project_id.to_string();
            let dept_id_err = dept_id.to_string();
            let agent_id_err = agent_id.to_string();
            let stderr_handle = tokio::spawn(async move {
                let mut reader = BufReader::new(stderr).lines();
                let mut lines: Vec<String> = Vec::new();
                let mut total_bytes: usize = 0;
                loop {
                    match reader.next_line().await {
                        Ok(Some(line)) => {
                            if total_bytes < MAX_OUTPUT_BYTES {
                                total_bytes += line.len();
                                let msg = serde_json::json!({
                                    "type": "agent:stderr",
                                    "projectId": project_id_err,
                                    "departmentId": dept_id_err,
                                    "taskId": task_id_err,
                                    "agentId": agent_id_err,
                                    "line": line,
                                });
                                let _ = tx_err.send(msg.to_string());
                                lines.push(line);
                            }
                        }
                        Ok(None) => break,
                        Err(e) => {
                            tracing::warn!(
                                task_id = %task_id_err,
                                error = %e,
                                "Error reading stderr"
                            );
                            break;
                        }
                    }
                }
                lines
            });

            // Wait with timeout + cancel
            let timeout_sec = dept.settings.execution_timeout_sec;

            let exit_status = if timeout_sec == 0 {
                tokio::select! {
                    result = child.wait() => {
                        result.with_context(|| format!(
                            "Failed to wait for {} process (task {})", binary, task.id
                        ))?
                    }
                    _ = cancel.notified() => {
                        tracing::info!(task_id = %task.id, "Task cancelled by user, killing process");
                        let _ = child.kill().await;
                        anyhow::bail!("Task {} cancelled by user", task.id);
                    }
                }
            } else {
                let secs = if timeout_sec > 0 {
                    timeout_sec
                } else {
                    DEFAULT_TIMEOUT_SEC
                };
                let timeout = Duration::from_secs(secs);
                tokio::select! {
                    result = child.wait() => {
                        result.with_context(|| format!(
                            "Failed to wait for {} process (task {})", binary, task.id
                        ))?
                    }
                    _ = tokio::time::sleep(timeout) => {
                        tracing::warn!(
                            task_id = %task.id,
                            timeout_sec = secs,
                            "Task execution timed out, killing process"
                        );
                        let _ = child.kill().await;
                        anyhow::bail!(
                            "Task {} timed out after {}s",
                            task.id,
                            secs
                        );
                    }
                    _ = cancel.notified() => {
                        tracing::info!(task_id = %task.id, "Task cancelled by user, killing process");
                        let _ = child.kill().await;
                        anyhow::bail!("Task {} cancelled by user", task.id);
                    }
                }
            };

            let (so, traj) = stdout_handle.await.unwrap_or_default();
            let se = stderr_handle.await.unwrap_or_default();

            (so, se, traj, exit_status.success())
        };

        let duration_sec = start.elapsed().as_secs();

        if !exit_success {
            let stderr_tail = summarize_output(&stderr_lines, 10);
            tracing::error!(
                task_id = %task.id,
                stderr_tail = %stderr_tail,
                "Agent exited with non-zero status"
            );
            anyhow::bail!(
                "Agent ({}) failed for task {}. stderr: {}",
                provider_name,
                task.id,
                stderr_tail
            );
        }

        // 6b. Detect agent question before building final result
        if let Some(question) = detect_question(&stdout_lines) {
            let options = extract_options(&stdout_lines);
            return Ok(ExecutionOutcome::QuestionDetected {
                question,
                options,
                partial_output: stdout_lines.join("\n"),
                files_changed: extract_changed_files(&stdout_lines),
                duration_sec,
            });
        }

        // 7. Build TaskResult
        let summary = summarize_output(&stdout_lines, 5);
        let files_changed = extract_changed_files(&stdout_lines);
        let stdout_excerpt = {
            let full = stdout_lines.join("\n");
            let len = full.len();
            if len > 2000 {
                Some(full[len - 2000..].to_string())
            } else if full.is_empty() {
                None
            } else {
                Some(full)
            }
        };

        tracing::info!(
            task_id = %task.id,
            duration_sec = duration_sec,
            files_changed = files_changed.len(),
            "Task execution completed successfully"
        );

        Ok(ExecutionOutcome::Completed(TaskResult {
            summary,
            files_changed,
            stdout_excerpt,
            duration_sec,
            trajectory,
        }))
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Detect whether the agent output contains a question for the user.
///
/// Strategy 1 (explicit marker): `[QUESTION]:` prefix on a line.
/// Strategy 2 (heuristic): last meaningful line ends with `?` and looks like natural language.
fn detect_question(stdout_lines: &[String]) -> Option<String> {
    // Strategy 1: explicit marker
    for line in stdout_lines.iter().rev() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("[QUESTION]:") {
            let q = rest.trim();
            if !q.is_empty() {
                return Some(q.to_string());
            }
        }
    }

    // Strategy 2: heuristic — last meaningful line is a question
    let last_meaningful = stdout_lines
        .iter()
        .rev()
        .map(|l| l.trim())
        .find(|l| !l.is_empty() && !l.starts_with("```") && !l.starts_with("---"));

    if let Some(line) = last_meaningful {
        if line.ends_with('?') {
            let word_count = line.split_whitespace().count();
            // Natural language question: 4-60 words, no heavy code markers
            if (4..=60).contains(&word_count)
                && !line.starts_with('{')
                && !line.starts_with('[')
                && !line.starts_with("//")
                && !line.contains("=>")
            {
                return Some(line.to_string());
            }
        }
    }

    None
}

/// Extract `[OPTION]:` lines from agent output.
/// Also detects numbered/lettered list items (e.g. `1)`, `A.`, `- `) that
/// appear after the last `[QUESTION]:` line.
fn extract_options(stdout_lines: &[String]) -> Vec<String> {
    let mut options = Vec::new();

    // Find the last [QUESTION]: line index
    let question_idx = stdout_lines
        .iter()
        .rposition(|l| l.trim().starts_with("[QUESTION]:"));

    let start = question_idx.map(|i| i + 1).unwrap_or(0);

    for line in &stdout_lines[start..] {
        let trimmed = line.trim();

        // Explicit [OPTION]: marker
        if let Some(rest) = trimmed.strip_prefix("[OPTION]:") {
            let opt = rest.trim();
            if !opt.is_empty() {
                options.push(opt.to_string());
            }
            continue;
        }

        // Numbered list: "1)", "1.", "2)", etc.
        if let Some(after) = trimmed
            .strip_prefix(|c: char| c.is_ascii_digit())
            .and_then(|s| s.strip_prefix(')').or_else(|| s.strip_prefix('.')))
        {
            let opt = after.trim();
            if !opt.is_empty() && opt.split_whitespace().count() >= 2 {
                options.push(opt.to_string());
            }
            continue;
        }

        // Lettered list: "A)", "B.", "a)", etc.
        if trimmed.len() >= 3 {
            let first = trimmed.as_bytes()[0];
            let second = trimmed.as_bytes()[1];
            if first.is_ascii_alphabetic()
                && (second == b')' || second == b'.')
                && trimmed.as_bytes()[2] == b' '
            {
                let opt = trimmed[2..].trim();
                if !opt.is_empty() && opt.split_whitespace().count() >= 2 {
                    options.push(opt.to_string());
                }
                continue;
            }
        }

        // Dash/bullet list items (only after a question)
        if question_idx.is_some() {
            if let Some(rest) = trimmed
                .strip_prefix("- ")
                .or_else(|| trimmed.strip_prefix("* "))
            {
                let opt = rest.trim();
                if !opt.is_empty() && opt.split_whitespace().count() >= 2 {
                    options.push(opt.to_string());
                }
            }
        }
    }

    options
}

// ---------------------------------------------------------------------------
// Activity detection — parses agent stdout to emit structured progress events
// ---------------------------------------------------------------------------

struct ActivityLine {
    kind: &'static str,
    message: String,
}

/// Source extensions used for file-path detection.
const FILE_EXTENSIONS: &[&str] = &[
    ".rs", ".ts", ".tsx", ".py", ".js", ".jsx", ".json", ".md", ".toml", ".yaml", ".yml", ".css",
    ".html", ".sql", ".sh", ".go", ".java", ".swift", ".kt", ".rb", ".cpp", ".c", ".h",
];

/// Classify a stdout line into an activity event, or `None` if the line is
/// noise (blank, code fences, indented code, repeated separators, etc.).
fn classify_activity_line(line: &str) -> Option<ActivityLine> {
    let trimmed = line.trim();

    // Skip empty / noise
    if trimmed.is_empty()
        || trimmed.starts_with("```")
        || trimmed.starts_with("---")
        || trimmed.starts_with("===")
        || trimmed.starts_with("|||")
        || trimmed.chars().all(|c| c == '-' || c == '=' || c == ' ')
    {
        return None;
    }

    // Skip indented code (4+ spaces or tab at start)
    if line.starts_with("    ") || line.starts_with('\t') {
        return None;
    }

    // Skip JSON/code-like lines
    if trimmed.starts_with('{') || trimmed.starts_with('[') || trimmed.starts_with("//") {
        return None;
    }

    let lower = trimmed.to_ascii_lowercase();

    // Detect file operations
    let file_keywords = [
        "creat", "writ", "edit", "modif", "updat", "delet", "remov", "read",
    ];
    let has_file_keyword = file_keywords.iter().any(|kw| lower.contains(kw));
    let has_file_path = trimmed.split_whitespace().any(|tok| {
        let cleaned = tok.trim_matches(|c: char| {
            c == '\'' || c == '"' || c == '`' || c == ',' || c == ':' || c == '(' || c == ')'
        });
        FILE_EXTENSIONS.iter().any(|ext| cleaned.ends_with(ext))
            || (cleaned.contains('/') && cleaned.len() > 3 && !cleaned.starts_with("http"))
    });

    if has_file_keyword && has_file_path {
        // Extract the file path token for a cleaner message
        let path = extract_path_token(trimmed).unwrap_or(trimmed);
        let msg = truncate_str(&format!("{} 파일을 수정하고 있어요", path), 200);
        return Some(ActivityLine {
            kind: "file",
            message: msg,
        });
    }

    // Detect build/test/install actions
    let action_patterns: &[(&[&str], &str)] = &[
        (&["running", "executing", "exec "], "명령을 실행하고 있어요"),
        (&["installing", "install "], "패키지를 설치하고 있어요"),
        (&["building", "compil", "bundl"], "빌드를 진행하고 있어요"),
        (
            &["testing", "test ", "running test"],
            "테스트를 실행하고 있어요",
        ),
        (
            &["analyzing", "analyz", "scanning"],
            "코드를 분석하고 있어요",
        ),
        (
            &["searching", "looking", "finding"],
            "코드를 탐색하고 있어요",
        ),
        (&["refactor"], "코드를 리팩토링하고 있어요"),
        (&["deploy", "publish"], "배포를 준비하고 있어요"),
    ];

    for (keywords, msg) in action_patterns {
        if keywords.iter().any(|kw| lower.contains(kw)) {
            return Some(ActivityLine {
                kind: "action",
                message: msg.to_string(),
            });
        }
    }

    // Detect thinking/reasoning lines (natural language, not code)
    // Heuristic: starts with uppercase or is a sentence with spaces, no heavy punctuation
    let word_count = trimmed.split_whitespace().count();
    if word_count >= 4
        && word_count <= 40
        && !trimmed.contains("  ") // not indented/aligned
        && !trimmed.starts_with('#')
        && !trimmed.starts_with('*')
        && !trimmed.starts_with('>')
    {
        // Looks like a natural language sentence — send it as-is
        let msg = truncate_str(trimmed, 200);
        return Some(ActivityLine {
            kind: "thinking",
            message: msg,
        });
    }

    None
}

/// Try to extract a file-path-like token from a line.
fn extract_path_token(line: &str) -> Option<&str> {
    for token in line.split_whitespace() {
        let cleaned = token.trim_matches(|c: char| {
            c == '\'' || c == '"' || c == '`' || c == ',' || c == ':' || c == '(' || c == ')'
        });
        if FILE_EXTENSIONS.iter().any(|ext| cleaned.ends_with(ext)) && cleaned.len() > 3 {
            return Some(cleaned);
        }
        if cleaned.contains('/') && cleaned.len() > 3 && !cleaned.starts_with("http") {
            return Some(cleaned);
        }
    }
    None
}

/// Truncate a string to `max` bytes at a char boundary.
fn truncate_str(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_string();
    }
    let mut end = max;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}...", &s[..end])
}

/// Scan stdout lines for references to changed files.
///
/// Heuristics:
/// - Lines starting with `M `, `A `, `D ` (git diff style)
/// - Lines containing keywords: "created", "modified", "wrote", "updated"
///   followed by a path-like token
/// - Tokens with common source file extensions
fn extract_changed_files(stdout_lines: &[String]) -> Vec<String> {
    use std::collections::HashSet;

    let change_keywords = ["created", "modified", "wrote", "updated"];
    let source_extensions = [
        ".rs", ".ts", ".tsx", ".py", ".js", ".json", ".md", ".toml", ".yaml", ".yml", ".css",
        ".html", ".jsx", ".sql", ".sh",
    ];

    let mut seen = HashSet::new();
    let mut files = Vec::new();

    for line in stdout_lines {
        let trimmed = line.trim();

        // Git diff-style prefixes
        if let Some(rest) = trimmed
            .strip_prefix("M ")
            .or_else(|| trimmed.strip_prefix("A "))
            .or_else(|| trimmed.strip_prefix("D "))
        {
            let path = rest.trim();
            if !path.is_empty() && seen.insert(path.to_string()) {
                files.push(path.to_string());
            }
            if files.len() >= MAX_EXTRACTED_FILES {
                return files;
            }
            continue;
        }

        // Keyword-based detection
        let lower = trimmed.to_ascii_lowercase();
        let has_keyword = change_keywords.iter().any(|kw| lower.contains(kw));
        if has_keyword {
            for token in trimmed.split_whitespace() {
                let cleaned = token.trim_matches(|c: char| {
                    c == '\'' || c == '"' || c == '`' || c == ',' || c == ':'
                });
                if source_extensions.iter().any(|ext| cleaned.ends_with(ext)) && cleaned.len() > 3 {
                    if seen.insert(cleaned.to_string()) {
                        files.push(cleaned.to_string());
                    }
                    if files.len() >= MAX_EXTRACTED_FILES {
                        return files;
                    }
                }
            }
        }
    }

    files
}

/// Take the last N non-empty lines from stdout and join them.
/// Truncate the result to 2000 characters.
fn summarize_output(stdout_lines: &[String], max_lines: usize) -> String {
    let non_empty: Vec<&str> = stdout_lines
        .iter()
        .map(|s| s.as_str())
        .filter(|s| !s.trim().is_empty())
        .collect();

    let start = non_empty.len().saturating_sub(max_lines);
    let mut joined = non_empty[start..].join("\n");

    if joined.len() > 2000 {
        // Truncate from the front to keep the most recent content
        let excess = joined.len() - 2000;
        joined = joined[excess..].to_string();
    }

    joined
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_git_style_changed_files() {
        let lines = vec![
            "M src/main.rs".to_string(),
            "A src/lib.rs".to_string(),
            "D old_file.py".to_string(),
            "Some other output".to_string(),
        ];
        let files = extract_changed_files(&lines);
        assert_eq!(files, vec!["src/main.rs", "src/lib.rs", "old_file.py"]);
    }

    #[test]
    fn extract_keyword_changed_files() {
        let lines = vec![
            "Successfully created src/handlers/auth.rs".to_string(),
            "Modified config.toml with new settings".to_string(),
            "Updated README.md".to_string(),
            "No changes here".to_string(),
        ];
        let files = extract_changed_files(&lines);
        assert!(files.contains(&"src/handlers/auth.rs".to_string()));
        assert!(files.contains(&"config.toml".to_string()));
        assert!(files.contains(&"README.md".to_string()));
    }

    #[test]
    fn extract_deduplicates_files() {
        let lines = vec![
            "M src/main.rs".to_string(),
            "Modified src/main.rs again".to_string(),
        ];
        let files = extract_changed_files(&lines);
        assert_eq!(
            files.iter().filter(|f| *f == "src/main.rs").count(),
            1,
            "should deduplicate"
        );
    }

    #[test]
    fn summarize_output_last_n_lines() {
        let lines: Vec<String> = (0..10).map(|i| format!("Line {}", i)).collect();
        let summary = summarize_output(&lines, 3);
        assert!(summary.contains("Line 7"));
        assert!(summary.contains("Line 8"));
        assert!(summary.contains("Line 9"));
        assert!(!summary.contains("Line 6"));
    }

    #[test]
    fn summarize_output_skips_empty() {
        let lines = vec![
            "First".to_string(),
            "".to_string(),
            "  ".to_string(),
            "Last".to_string(),
        ];
        let summary = summarize_output(&lines, 5);
        assert!(summary.contains("First"));
        assert!(summary.contains("Last"));
        assert!(!summary.contains("  "));
    }

    #[test]
    fn summarize_output_truncates_long() {
        let long_line = "x".repeat(3000);
        let lines = vec![long_line];
        let summary = summarize_output(&lines, 5);
        assert!(summary.len() <= 2000);
    }

    #[test]
    fn classify_file_activity() {
        let line = "I'll now edit src/main.rs to fix the bug";
        let activity = classify_activity_line(line);
        assert!(activity.is_some());
        let a = activity.unwrap();
        assert_eq!(a.kind, "file");
        assert!(a.message.contains("src/main.rs"));
    }

    #[test]
    fn classify_action_activity() {
        let line = "Installing dependencies for the project";
        let activity = classify_activity_line(line);
        assert!(activity.is_some());
        let a = activity.unwrap();
        assert_eq!(a.kind, "action");
        assert!(a.message.contains("패키지"));
    }

    #[test]
    fn classify_thinking_activity() {
        let line = "The current implementation uses a HashMap to store the entries";
        let activity = classify_activity_line(line);
        assert!(activity.is_some());
        let a = activity.unwrap();
        assert_eq!(a.kind, "thinking");
    }

    #[test]
    fn classify_skips_noise() {
        assert!(classify_activity_line("").is_none());
        assert!(classify_activity_line("```rust").is_none());
        assert!(classify_activity_line("---").is_none());
        assert!(classify_activity_line("    let x = 42;").is_none());
        assert!(classify_activity_line("{\"key\": \"value\"}").is_none());
    }

    #[test]
    fn truncate_str_basic() {
        let s = "Hello, world!";
        assert_eq!(truncate_str(s, 100), "Hello, world!");
        let t = truncate_str(s, 5);
        assert!(t.len() <= 8); // 5 + "..."
        assert!(t.ends_with("..."));
    }

    #[test]
    fn detect_question_explicit_marker() {
        let lines = vec![
            "I'm working on the task...".to_string(),
            "[QUESTION]: Which database should I use, PostgreSQL or MySQL?".to_string(),
        ];
        let q = detect_question(&lines);
        assert_eq!(
            q,
            Some("Which database should I use, PostgreSQL or MySQL?".to_string())
        );
    }

    #[test]
    fn detect_question_heuristic() {
        let lines = vec![
            "I've analyzed the code.".to_string(),
            "Should I use the existing auth module or create a new one?".to_string(),
        ];
        let q = detect_question(&lines);
        assert!(q.is_some());
        assert!(q.unwrap().contains("auth module"));
    }

    #[test]
    fn detect_question_no_false_positive() {
        let lines = vec!["Fixed the bug.".to_string(), "All tests pass.".to_string()];
        assert!(detect_question(&lines).is_none());
    }

    #[test]
    fn detect_question_ignores_code_questions() {
        let lines = vec!["// TODO: should we refactor this?".to_string()];
        assert!(detect_question(&lines).is_none());
    }

    #[test]
    fn extract_options_explicit_marker() {
        let lines = vec![
            "[QUESTION]: Which database should I use?".to_string(),
            "[OPTION]: PostgreSQL - battle tested, great for complex queries".to_string(),
            "[OPTION]: MySQL - simpler setup, good for read-heavy workloads".to_string(),
            "[OPTION]: SQLite - embedded, no server needed".to_string(),
        ];
        let opts = extract_options(&lines);
        assert_eq!(opts.len(), 3);
        assert!(opts[0].contains("PostgreSQL"));
        assert!(opts[1].contains("MySQL"));
        assert!(opts[2].contains("SQLite"));
    }

    #[test]
    fn extract_options_numbered_list() {
        let lines = vec![
            "[QUESTION]: How should we structure this?".to_string(),
            "1) Use a monorepo with shared packages".to_string(),
            "2) Split into separate repositories".to_string(),
        ];
        let opts = extract_options(&lines);
        assert_eq!(opts.len(), 2);
        assert!(opts[0].contains("monorepo"));
    }

    #[test]
    fn extract_options_lettered_list() {
        let lines = vec![
            "[QUESTION]: Pick a framework".to_string(),
            "A) React with TypeScript".to_string(),
            "B) Vue with TypeScript".to_string(),
        ];
        let opts = extract_options(&lines);
        assert_eq!(opts.len(), 2);
    }

    #[test]
    fn extract_options_dash_list() {
        let lines = vec![
            "[QUESTION]: Which approach?".to_string(),
            "- Refactor the existing module entirely".to_string(),
            "- Add a wrapper around the legacy code".to_string(),
        ];
        let opts = extract_options(&lines);
        assert_eq!(opts.len(), 2);
    }

    #[test]
    fn extract_options_none_when_no_question() {
        let lines = vec!["Just some output".to_string(), "All done.".to_string()];
        let opts = extract_options(&lines);
        assert!(opts.is_empty());
    }
}
