use std::{
    collections::{HashMap, HashSet},
    hash::{DefaultHasher, Hash, Hasher},
    path::{Path, PathBuf},
    process::Stdio,
    time::UNIX_EPOCH,
};

use tokio::{fs, process::Command};

use crate::domain::runtime::rag_context_policy::truncate_with_ellipsis;

use super::auto_stage_executor::summarize_paths;

const WORKTREE_ROOT_DIR: &str = ".agentCompany/worktrees";

// ── Structs ────────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
pub(super) struct RuntimeWorktreeSession {
    pub path: PathBuf,
    pub branch: String,
    pub base_branch: String,
    pub base_ref: String,
}

#[derive(Debug, Clone)]
pub(super) struct RuntimeWorktreeInfo {
    pub key: String,
    pub path: PathBuf,
    pub branch: Option<String>,
    pub head: Option<String>,
}

// ── Low-level git helpers ──────────────────────────────────────────────────

fn sanitize_git_segment(raw: &str) -> String {
    let mut value = raw
        .trim()
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || ch == '.' {
                ch.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect::<String>();
    while value.contains("--") {
        value = value.replace("--", "-");
    }
    value = value.trim_matches('-').to_string();
    if value.is_empty() {
        "work".to_string()
    } else {
        value
    }
}

fn build_runtime_worktree_path(workdir: &Path, key: &str) -> PathBuf {
    workdir.join(WORKTREE_ROOT_DIR).join(key)
}

fn normalize_runtime_worktree_key(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    if trimmed
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || ch == '.')
    {
        Some(trimmed.to_string())
    } else {
        None
    }
}

async fn run_git_output(workdir: &Path, args: &[String]) -> Result<std::process::Output, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(workdir)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .await
        .map_err(|error| format!("git {} 실행 실패: {}", args.join(" "), error))?;

    Ok(output)
}

async fn run_git_checked(workdir: &Path, args: &[String]) -> Result<(), String> {
    let output = run_git_output(workdir, args).await?;
    if output.status.success() {
        return Ok(());
    }

    let stderr = String::from_utf8_lossy(&output.stderr);
    let preview = truncate_with_ellipsis(stderr.trim(), 240);
    Err(format!(
        "git {} 실패(code={}): {}",
        args.join(" "),
        output.status.code().unwrap_or(-1),
        if preview.is_empty() {
            "원인 미상".to_string()
        } else {
            preview
        }
    ))
}

async fn run_git_capture(workdir: &Path, args: &[String]) -> Result<String, String> {
    let output = run_git_output(workdir, args).await?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let preview = truncate_with_ellipsis(stderr.trim(), 240);
        return Err(format!(
            "git {} 실패(code={}): {}",
            args.join(" "),
            output.status.code().unwrap_or(-1),
            if preview.is_empty() {
                "원인 미상".to_string()
            } else {
                preview
            }
        ));
    }

    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

async fn git_ref_exists(workdir: &Path, ref_name: &str) -> bool {
    let output = Command::new("git")
        .arg("-C")
        .arg(workdir)
        .args(["show-ref", "--verify", "--quiet", ref_name])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .await;
    matches!(output, Ok(result) if result.status.success())
}

async fn remove_worktree_if_exists(workdir: &Path, worktree_path: &Path) -> Result<(), String> {
    if fs::metadata(worktree_path).await.is_err() {
        return Ok(());
    }

    let path_str = worktree_path.to_string_lossy().to_string();
    let _ = run_git_checked(
        workdir,
        &[
            "worktree".to_string(),
            "remove".to_string(),
            "--force".to_string(),
            path_str.clone(),
        ],
    )
    .await;

    if let Err(error) = fs::remove_dir_all(worktree_path).await
        && fs::metadata(worktree_path).await.is_ok()
    {
        return Err(format!(
            "기존 worktree 디렉터리 정리 실패({}): {}",
            path_str, error
        ));
    }

    Ok(())
}

async fn resolve_base_ref(workdir: &Path, base_branch: &str) -> Result<String, String> {
    let normalized = if base_branch.trim().is_empty() {
        "main".to_string()
    } else {
        base_branch.trim().to_string()
    };

    let _ = run_git_checked(
        workdir,
        &[
            "fetch".to_string(),
            "origin".to_string(),
            normalized.clone(),
        ],
    )
    .await;

    if git_ref_exists(workdir, format!("refs/heads/{normalized}").as_str()).await {
        return Ok(normalized);
    }

    let remote_ref = format!("refs/remotes/origin/{normalized}");
    if git_ref_exists(workdir, remote_ref.as_str()).await {
        return Ok(format!("origin/{normalized}"));
    }

    Err(format!(
        "기준 브랜치 `{}`를 찾지 못했습니다. (local/origin 모두 없음)",
        normalized
    ))
}

async fn ensure_local_base_branch(workdir: &Path, base_branch: &str) -> Result<(), String> {
    if git_ref_exists(workdir, format!("refs/heads/{base_branch}").as_str()).await {
        return Ok(());
    }

    let remote_ref = format!("refs/remotes/origin/{base_branch}");
    if !git_ref_exists(workdir, remote_ref.as_str()).await {
        return Err(format!(
            "기준 브랜치 `{}`를 찾지 못했습니다. (local/origin 모두 없음)",
            base_branch
        ));
    }

    run_git_checked(
        workdir,
        &[
            "branch".to_string(),
            base_branch.to_string(),
            format!("origin/{base_branch}"),
        ],
    )
    .await
}

async fn ensure_merge_ready_worktree(workdir: &Path, base_branch: &str) -> Result<(), String> {
    let current_branch = read_git_current_branch(workdir).await;
    if current_branch.as_deref() != Some(base_branch) {
        return Err(format!(
            "현재 워킹디렉터리가 기준 브랜치 `{}`에 있지 않습니다 (current={})",
            base_branch,
            current_branch.unwrap_or_else(|| "(detached-or-unknown)".to_string())
        ));
    }
    Ok(())
}

async fn read_git_conflict_paths(workdir: &Path) -> Vec<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(workdir)
        .args(["diff", "--name-only", "--diff-filter=U"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .await;

    let Ok(output) = output else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }

    let mut values = String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.replace('\\', "/"))
        .collect::<Vec<_>>();
    values.sort();
    values
}

async fn read_git_tracked_changed_paths(workdir: &Path) -> Result<Vec<String>, String> {
    let output = run_git_capture(
        workdir,
        &[
            "status".to_string(),
            "--porcelain".to_string(),
            "--untracked-files=no".to_string(),
        ],
    )
    .await?;

    let mut values = output
        .lines()
        .filter_map(normalize_git_status_path)
        .collect::<Vec<_>>();
    values.sort();
    values.dedup();
    Ok(values)
}

async fn checkpoint_tracked_changes_before_merge(
    target_worktree_path: &Path,
    source_branch: &str,
) -> Result<Option<String>, String> {
    let tracked_paths = read_git_tracked_changed_paths(target_worktree_path).await?;
    if tracked_paths.is_empty() {
        return Ok(None);
    }

    run_git_checked(target_worktree_path, &["add".to_string(), "-u".to_string()]).await?;

    let staged_paths = run_git_capture(
        target_worktree_path,
        &[
            "diff".to_string(),
            "--cached".to_string(),
            "--name-only".to_string(),
        ],
    )
    .await?;
    if staged_paths.trim().is_empty() {
        return Ok(None);
    }

    let commit_message = format!(
        "merge-prep: checkpoint tracked changes before merging {}",
        sanitize_git_segment(source_branch)
    );
    run_git_checked(
        target_worktree_path,
        &[
            "commit".to_string(),
            "-m".to_string(),
            commit_message.to_string(),
        ],
    )
    .await?;

    let commit = run_git_capture(
        target_worktree_path,
        &["rev-parse".to_string(), "HEAD".to_string()],
    )
    .await?;
    Ok(Some(commit))
}

async fn auto_resolve_merge_conflicts(
    target_worktree_path: &Path,
    source_branch: &str,
    conflicts: &[String],
) -> Result<String, String> {
    if conflicts.is_empty() {
        return Err("자동 충돌 해소 대상 파일이 없습니다.".to_string());
    }

    let mut resolved_with_ours = Vec::<String>::new();
    let mut resolved_with_theirs = Vec::<String>::new();
    let mut unresolved = Vec::<String>::new();

    for path in conflicts {
        let prefer_ours = path.starts_with(".agentCompany/");
        let preferred_side = if prefer_ours { "--ours" } else { "--theirs" };
        let fallback_side = if prefer_ours { "--theirs" } else { "--ours" };

        let checkout_result = run_git_checked(
            target_worktree_path,
            &[
                "checkout".to_string(),
                preferred_side.to_string(),
                "--".to_string(),
                path.to_string(),
            ],
        )
        .await;

        let used_side = if checkout_result.is_ok() {
            preferred_side
        } else {
            let fallback = run_git_checked(
                target_worktree_path,
                &[
                    "checkout".to_string(),
                    fallback_side.to_string(),
                    "--".to_string(),
                    path.to_string(),
                ],
            )
            .await;
            if fallback.is_ok() {
                fallback_side
            } else {
                unresolved.push(path.to_string());
                continue;
            }
        };

        if run_git_checked(
            target_worktree_path,
            &["add".to_string(), "--".to_string(), path.to_string()],
        )
        .await
        .is_err()
        {
            unresolved.push(path.to_string());
            continue;
        }

        if used_side == "--ours" {
            resolved_with_ours.push(path.to_string());
        } else {
            resolved_with_theirs.push(path.to_string());
        }
    }

    if !unresolved.is_empty() {
        return Err(format!(
            "자동 충돌 해소 실패(unresolved={}): {}",
            unresolved.len(),
            summarize_paths(&unresolved, 8)
        ));
    }

    run_git_checked(
        target_worktree_path,
        &[
            "commit".to_string(),
            "-m".to_string(),
            format!(
                "merge: auto-resolved conflicts for {} (ours={}, theirs={})",
                sanitize_git_segment(source_branch),
                resolved_with_ours.len(),
                resolved_with_theirs.len()
            ),
        ],
    )
    .await?;

    run_git_capture(
        target_worktree_path,
        &["rev-parse".to_string(), "HEAD".to_string()],
    )
    .await
}

// ── Git status path parsing (private helper) ───────────────────────────────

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

// ── Path fingerprinting ────────────────────────────────────────────────────

pub(super) async fn compute_path_fingerprint(workdir: &Path, relative_path: &str) -> u64 {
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

// ── Worktree management (pub(super)) ───────────────────────────────────────

pub(super) async fn list_runtime_worktrees(
    workdir: &Path,
) -> Result<Vec<RuntimeWorktreeInfo>, String> {
    let root = workdir.join(WORKTREE_ROOT_DIR);
    if fs::metadata(&root).await.is_err() {
        return Ok(Vec::new());
    }

    let mut entries = fs::read_dir(&root)
        .await
        .map_err(|error| format!("worktree 루트 조회 실패({}): {}", root.display(), error))?;
    let mut items = Vec::new();

    while let Ok(Some(entry)) = entries.next_entry().await {
        let path = entry.path();
        let metadata = match entry.metadata().await {
            Ok(value) => value,
            Err(_) => continue,
        };
        if !metadata.is_dir() {
            continue;
        }

        let key = entry.file_name().to_string_lossy().to_string();
        let branch = read_git_current_branch(&path).await;
        let head = run_git_capture(
            &path,
            &[
                "rev-parse".to_string(),
                "--short".to_string(),
                "HEAD".to_string(),
            ],
        )
        .await
        .ok()
        .filter(|value| !value.trim().is_empty());

        items.push(RuntimeWorktreeInfo {
            key,
            path,
            branch,
            head,
        });
    }

    items.sort_by(|left, right| left.key.cmp(&right.key));
    Ok(items)
}

pub(super) async fn remove_runtime_worktree_by_key(
    workdir: &Path,
    key: &str,
) -> Result<String, String> {
    let normalized_key = normalize_runtime_worktree_key(key)
        .ok_or_else(|| format!("유효하지 않은 worktree key입니다: {}", key))?;
    let path = build_runtime_worktree_path(workdir, &normalized_key);
    if fs::metadata(&path).await.is_err() {
        return Err(format!(
            "요청한 worktree가 존재하지 않습니다: {}",
            path.display()
        ));
    }

    let branch = read_git_current_branch(&path).await;
    remove_worktree_if_exists(workdir, &path).await?;

    if let Some(branch) = branch {
        let trimmed = branch.trim();
        if !trimmed.is_empty()
            && git_ref_exists(workdir, format!("refs/heads/{trimmed}").as_str()).await
        {
            let _ = run_git_checked(
                workdir,
                &["branch".to_string(), "-D".to_string(), trimmed.to_string()],
            )
            .await;
        }
    }

    Ok(format!(
        "key={} path={}",
        normalized_key,
        path.to_string_lossy()
    ))
}

pub(super) async fn prepare_runtime_worktree(
    workdir: &Path,
    base_branch: &str,
    work_id: &str,
) -> Result<RuntimeWorktreeSession, String> {
    run_git_checked(
        workdir,
        &["rev-parse".to_string(), "--is-inside-work-tree".to_string()],
    )
    .await?;

    let normalized_base = if base_branch.trim().is_empty() {
        "main".to_string()
    } else {
        base_branch.trim().to_string()
    };
    let base_ref = resolve_base_ref(workdir, &normalized_base).await?;

    let slug = sanitize_git_segment(work_id);
    let branch = format!("agent/work/{slug}");
    let worktree_path = build_runtime_worktree_path(workdir, &slug);
    if let Some(parent) = worktree_path.parent() {
        fs::create_dir_all(parent)
            .await
            .map_err(|error| format!("worktree 상위 디렉터리 생성 실패: {}", error))?;
    }

    let _ = run_git_checked(workdir, &["worktree".to_string(), "prune".to_string()]).await;
    remove_worktree_if_exists(workdir, &worktree_path).await?;

    if git_ref_exists(workdir, format!("refs/heads/{branch}").as_str()).await {
        run_git_checked(
            workdir,
            &["branch".to_string(), "-D".to_string(), branch.clone()],
        )
        .await?;
    }

    run_git_checked(
        workdir,
        &[
            "worktree".to_string(),
            "add".to_string(),
            "-b".to_string(),
            branch.clone(),
            worktree_path.to_string_lossy().to_string(),
            base_ref.clone(),
        ],
    )
    .await?;

    Ok(RuntimeWorktreeSession {
        path: worktree_path,
        branch,
        base_branch: normalized_base,
        base_ref,
    })
}

pub(super) async fn recover_runtime_worktree_session(
    workdir: &Path,
    base_branch: &str,
    work_id: &str,
) -> Result<Option<RuntimeWorktreeSession>, String> {
    let slug = sanitize_git_segment(work_id);
    let expected_branch = format!("agent/work/{slug}");
    let worktree_path = build_runtime_worktree_path(workdir, &slug);
    if fs::metadata(&worktree_path).await.is_err() {
        return Ok(None);
    }

    run_git_checked(
        &worktree_path,
        &["rev-parse".to_string(), "--is-inside-work-tree".to_string()],
    )
    .await?;

    let mut branch = read_git_current_branch(&worktree_path)
        .await
        .unwrap_or_else(|| expected_branch.clone());
    if branch.trim().is_empty() {
        branch = expected_branch.clone();
    }

    if !git_ref_exists(workdir, format!("refs/heads/{branch}").as_str()).await {
        if git_ref_exists(workdir, format!("refs/heads/{expected_branch}").as_str()).await {
            branch = expected_branch.clone();
        } else {
            return Err(format!(
                "복구 가능한 task worktree branch를 찾지 못했습니다: {}",
                branch
            ));
        }
    }

    let normalized_base = if base_branch.trim().is_empty() {
        "main".to_string()
    } else {
        base_branch.trim().to_string()
    };
    let base_ref = resolve_base_ref(workdir, &normalized_base)
        .await
        .unwrap_or_else(|_| normalized_base.clone());

    Ok(Some(RuntimeWorktreeSession {
        path: worktree_path,
        branch,
        base_branch: normalized_base,
        base_ref,
    }))
}

pub(super) async fn cleanup_runtime_worktree(
    workdir: &Path,
    session: &RuntimeWorktreeSession,
) -> Result<(), String> {
    let mut issues = Vec::new();
    if let Err(error) = remove_worktree_if_exists(workdir, &session.path).await {
        issues.push(error);
    }

    if git_ref_exists(workdir, format!("refs/heads/{}", session.branch).as_str()).await
        && let Err(error) = run_git_checked(
            workdir,
            &[
                "branch".to_string(),
                "-D".to_string(),
                session.branch.clone(),
            ],
        )
        .await
    {
        issues.push(error);
    }

    if issues.is_empty() {
        Ok(())
    } else {
        Err(issues.join(" | "))
    }
}

pub(super) async fn checkpoint_runtime_worktree_commit(
    worktree_path: &Path,
    message: &str,
) -> Result<Option<String>, String> {
    run_git_checked(worktree_path, &["add".to_string(), "-A".to_string()]).await?;

    let staged_paths = run_git_capture(
        worktree_path,
        &[
            "diff".to_string(),
            "--cached".to_string(),
            "--name-only".to_string(),
        ],
    )
    .await?;
    if staged_paths.trim().is_empty() {
        return Ok(None);
    }

    run_git_checked(
        worktree_path,
        &["commit".to_string(), "-m".to_string(), message.to_string()],
    )
    .await?;

    let commit = run_git_capture(
        worktree_path,
        &["rev-parse".to_string(), "HEAD".to_string()],
    )
    .await?;
    Ok(Some(commit))
}

pub(super) async fn merge_runtime_branch_into_worktree(
    target_worktree_path: &Path,
    source_branch: &str,
) -> Result<String, String> {
    let branch = source_branch.trim();
    if branch.is_empty() {
        return Err("병합 대상 branch가 비어 있습니다.".to_string());
    }

    let pre_merge_checkpoint =
        checkpoint_tracked_changes_before_merge(target_worktree_path, branch).await?;

    let merge_result = run_git_checked(
        target_worktree_path,
        &[
            "merge".to_string(),
            "--no-ff".to_string(),
            "--no-edit".to_string(),
            branch.to_string(),
        ],
    )
    .await;

    if let Err(error) = merge_result {
        let conflicts = read_git_conflict_paths(target_worktree_path).await;
        if !conflicts.is_empty() {
            match auto_resolve_merge_conflicts(target_worktree_path, branch, &conflicts).await {
                Ok(commit) => return Ok(commit),
                Err(resolve_error) => {
                    let _ = run_git_checked(
                        target_worktree_path,
                        &["merge".to_string(), "--abort".to_string()],
                    )
                    .await;
                    let checkpoint_info = pre_merge_checkpoint
                        .as_deref()
                        .map(|value| format!("preMergeCheckpoint={value}"))
                        .unwrap_or_else(|| "preMergeCheckpoint=-".to_string());
                    return Err(format!(
                        "branch 병합 실패({}) + 자동 충돌 해소 실패: {} (충돌 파일={} {})",
                        branch,
                        resolve_error,
                        summarize_paths(&conflicts, 8),
                        checkpoint_info
                    ));
                }
            }
        }

        let conflict_summary = if conflicts.is_empty() {
            "conflict 파일을 판독하지 못했습니다.".to_string()
        } else {
            format!("충돌 파일={}", summarize_paths(&conflicts, 8))
        };
        let checkpoint_info = pre_merge_checkpoint
            .as_deref()
            .map(|value| format!("preMergeCheckpoint={value}"))
            .unwrap_or_else(|| "preMergeCheckpoint=-".to_string());
        return Err(format!(
            "branch 병합 실패({}): {} ({}, {})",
            branch, error, conflict_summary, checkpoint_info
        ));
    }

    run_git_capture(
        target_worktree_path,
        &["rev-parse".to_string(), "HEAD".to_string()],
    )
    .await
}

pub(super) async fn finalize_runtime_worktree_merge(
    workdir: &Path,
    session: &RuntimeWorktreeSession,
    work_id: &str,
) -> Result<String, String> {
    let commit_message = format!(
        "work({}): stage execution result",
        sanitize_git_segment(work_id)
    );
    let task_commit =
        match checkpoint_runtime_worktree_commit(&session.path, &commit_message).await? {
            Some(commit) => commit,
            None => {
                run_git_capture(
                    &session.path,
                    &["rev-parse".to_string(), "HEAD".to_string()],
                )
                .await?
            }
        };

    ensure_local_base_branch(workdir, &session.base_branch).await?;

    let root_on_base_branch =
        read_git_current_branch(workdir).await.as_deref() == Some(session.base_branch.as_str());
    let (merged_commit, merge_mode) = if root_on_base_branch {
        if let Err(error) = ensure_merge_ready_worktree(workdir, &session.base_branch).await {
            let _ = cleanup_runtime_worktree(workdir, session).await;
            return Err(format!(
                "기준 브랜치 직접 병합 준비 실패(base={}): {}",
                session.base_branch, error
            ));
        }
        let merged_commit = match merge_runtime_branch_into_worktree(workdir, &session.branch).await
        {
            Ok(commit) => commit,
            Err(error) => {
                let _ = cleanup_runtime_worktree(workdir, session).await;
                return Err(format!(
                    "기준 브랜치 직접 병합 실패(base={} branch={}): {}",
                    session.base_branch, session.branch, error
                ));
            }
        };
        cleanup_runtime_worktree(workdir, session).await?;
        (merged_commit, "direct-root-branch")
    } else {
        let merge_key = format!("merge-{}", sanitize_git_segment(work_id));
        let merge_path = build_runtime_worktree_path(workdir, &merge_key);
        if let Some(parent) = merge_path.parent() {
            fs::create_dir_all(parent)
                .await
                .map_err(|error| format!("merge worktree 상위 디렉터리 생성 실패: {}", error))?;
        }
        remove_worktree_if_exists(workdir, &merge_path).await?;

        run_git_checked(
            workdir,
            &[
                "worktree".to_string(),
                "add".to_string(),
                merge_path.to_string_lossy().to_string(),
                session.base_branch.clone(),
            ],
        )
        .await?;

        let merged_commit =
            match merge_runtime_branch_into_worktree(&merge_path, &session.branch).await {
                Ok(commit) => commit,
                Err(error) => {
                    let _ = remove_worktree_if_exists(workdir, &merge_path).await;
                    let _ = cleanup_runtime_worktree(workdir, session).await;
                    return Err(format!(
                        "worktree 병합 실패(base={} branch={} baseRef={}): {}",
                        session.base_branch, session.branch, session.base_ref, error
                    ));
                }
            };
        remove_worktree_if_exists(workdir, &merge_path).await?;
        cleanup_runtime_worktree(workdir, session).await?;
        (merged_commit, "merge-worktree")
    };

    Ok(format!(
        "baseBranch={} baseRef={} workBranch={} taskCommit={} mergedCommit={} mergeMode={}",
        session.base_branch,
        session.base_ref,
        session.branch,
        task_commit,
        merged_commit,
        merge_mode
    ))
}

// ── Git state inspection (pub(super)) ──────────────────────────────────────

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

pub(super) async fn read_git_current_branch(workdir: &Path) -> Option<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(workdir)
        .arg("branch")
        .arg("--show-current")
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .await
        .ok()?;
    if !output.status.success() {
        return None;
    }

    let branch = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if branch.is_empty() {
        None
    } else {
        Some(branch)
    }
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
