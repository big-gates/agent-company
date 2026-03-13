use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::broadcast;

use crate::domain::project::entities::{Agent, Department};
use crate::domain::project::shared_context::SharedContext;
use crate::domain::project::task::{Task, TaskResult};

use super::prompt_builder;

/// Maximum stdout/stderr bytes to accumulate (50 KB).
const MAX_OUTPUT_BYTES: usize = 50 * 1024;

/// Maximum number of file paths to extract from output.
const MAX_EXTRACTED_FILES: usize = 50;

/// Default execution timeout in seconds if the department doesn't specify one.
const DEFAULT_TIMEOUT_SEC: u64 = 600;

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
    ) -> Result<TaskResult> {
        let start = Instant::now();

        // 1. Build prompts
        let system_prompt =
            prompt_builder::build_system_prompt(agent, dept, &self.project_name);
        let task_prompt =
            prompt_builder::build_task_prompt(task, pending_contexts, &[]);
        let cli_args =
            prompt_builder::build_cli_args(agent, &system_prompt, &task_prompt);
        let binary = prompt_builder::agent_type_to_binary(&agent.agent_type);

        tracing::info!(
            task_id = %task.id,
            agent_id = %agent.id,
            binary = binary,
            dept = %dept.name,
            "Spawning agent CLI for task"
        );

        // 2. Spawn subprocess
        let mut child = Command::new(binary)
            .args(&cli_args)
            .current_dir(&dept.workdir)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .with_context(|| {
                format!("Failed to spawn {} for task {}", binary, task.id)
            })?;

        let stdout = child
            .stdout
            .take()
            .with_context(|| "Failed to capture stdout")?;
        let stderr = child
            .stderr
            .take()
            .with_context(|| "Failed to capture stderr")?;

        // 3. Spawn stdout reader
        let tx_out = push_tx.clone();
        let task_id_out = task.id.clone();
        let project_id_out = project_id.to_string();
        let dept_id_out = dept_id.to_string();
        let agent_id_out = agent_id.to_string();
        let stdout_handle = tokio::spawn(async move {
            let mut reader = BufReader::new(stdout).lines();
            let mut lines: Vec<String> = Vec::new();
            let mut total_bytes: usize = 0;
            loop {
                match reader.next_line().await {
                    Ok(Some(line)) => {
                        if total_bytes < MAX_OUTPUT_BYTES {
                            total_bytes += line.len();
                            // Broadcast structured JSON — ignore errors (no subscribers is fine)
                            let msg = serde_json::json!({
                                "type": "agent:stdout",
                                "projectId": project_id_out,
                                "departmentId": dept_id_out,
                                "taskId": task_id_out,
                                "agentId": agent_id_out,
                                "line": line,
                            });
                            let _ = tx_out.send(msg.to_string());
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
            lines
        });

        // 4. Spawn stderr reader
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

        // 5. Wait (with optional timeout)
        // execution_timeout_sec == 0 means no timeout (unlimited).
        let timeout_sec = dept.settings.execution_timeout_sec;

        let exit_status = if timeout_sec == 0 {
            // No timeout — wait indefinitely
            child.wait().await.with_context(|| format!(
                "Failed to wait for {} process (task {})", binary, task.id
            ))?
        } else {
            let secs = if timeout_sec > 0 { timeout_sec } else { DEFAULT_TIMEOUT_SEC };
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
            }
        };

        // 6. Collect reader results
        let stdout_lines = stdout_handle.await.unwrap_or_default();
        let stderr_lines = stderr_handle.await.unwrap_or_default();

        let duration_sec = start.elapsed().as_secs();

        if !exit_status.success() {
            let code = exit_status.code().unwrap_or(-1);
            let stderr_tail = summarize_output(&stderr_lines, 10);
            tracing::error!(
                task_id = %task.id,
                exit_code = code,
                stderr_tail = %stderr_tail,
                "Agent CLI exited with non-zero status"
            );
            anyhow::bail!(
                "Agent CLI ({}) exited with code {} for task {}. stderr: {}",
                binary,
                code,
                task.id,
                stderr_tail
            );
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

        Ok(TaskResult {
            summary,
            files_changed,
            stdout_excerpt,
            duration_sec,
        })
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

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
        ".rs", ".ts", ".tsx", ".py", ".js", ".json", ".md", ".toml", ".yaml",
        ".yml", ".css", ".html", ".jsx", ".sql", ".sh",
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
                if source_extensions.iter().any(|ext| cleaned.ends_with(ext))
                    && cleaned.len() > 3
                {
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
}
