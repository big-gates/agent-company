use std::{
    collections::{HashMap, HashSet},
    path::Path,
    process::Stdio,
};

use tokio::{fs, process::Command};

use crate::domain::runtime::rag_context_policy::truncate_with_ellipsis;

use super::git_worktree::compute_path_fingerprint;

// ── Constants ────────────────────────────────────────────────────────────────

pub(super) const RUNTIME_STDOUT_CAPTURE_FILE: &str = "_runtime-stream.log";
pub(super) const FORBIDDEN_TEMPLATE_SOURCE_PREFIXES: [&str; 2] =
    ["knowledge-base/", "rag-agent-core/"];

// ── Path normalization / matching helpers ─────────────────────────────────────

pub(super) fn normalize_path_value(raw: &str) -> String {
    raw.trim()
        .trim_matches(|ch: char| matches!(ch, '`' | '"' | '\''))
        .replace('\\', "/")
}

pub(super) fn normalize_target_scope_patterns(values: &[String]) -> Vec<String> {
    values
        .iter()
        .map(|value| normalize_path_value(value))
        .filter(|value| !value.is_empty())
        .collect::<Vec<_>>()
}

pub(super) fn wildcard_match(pattern: &str, text: &str) -> bool {
    let p = pattern.chars().collect::<Vec<_>>();
    let t = text.chars().collect::<Vec<_>>();
    let mut dp = vec![vec![false; t.len() + 1]; p.len() + 1];
    dp[0][0] = true;

    for i in 1..=p.len() {
        if p[i - 1] == '*' {
            dp[i][0] = dp[i - 1][0];
        }
    }

    for i in 1..=p.len() {
        for j in 1..=t.len() {
            if p[i - 1] == '*' {
                dp[i][j] = dp[i - 1][j] || dp[i][j - 1];
            } else if p[i - 1] == '?' || p[i - 1] == t[j - 1] {
                dp[i][j] = dp[i - 1][j - 1];
            }
        }
    }

    dp[p.len()][t.len()]
}

pub(super) fn path_matches_target_scope(path: &str, pattern: &str) -> bool {
    let normalized_path = normalize_path_value(path);
    let normalized_pattern = normalize_path_value(pattern)
        .replace("**", "*")
        .trim_end_matches('/')
        .to_string();
    if normalized_pattern.is_empty() {
        return false;
    }

    if !normalized_pattern.contains('*') && !normalized_pattern.contains('?') {
        if normalized_path == normalized_pattern {
            return true;
        }
        return normalized_path.starts_with(&format!("{}/", normalized_pattern));
    }

    wildcard_match(&normalized_pattern, &normalized_path)
}

// ── Out-of-scope / target-file hit ratio ─────────────────────────────────────

pub(super) fn collect_out_of_scope_source_paths(
    source_paths: &[String],
    target_patterns: &[String],
) -> Vec<String> {
    let normalized_patterns = normalize_target_scope_patterns(target_patterns);
    if normalized_patterns.is_empty() {
        return Vec::new();
    }

    let mut out_of_scope = source_paths
        .iter()
        .filter(|path| {
            let normalized_path = normalize_path_value(path);
            !normalized_patterns
                .iter()
                .any(|pattern| path_matches_target_scope(&normalized_path, pattern))
        })
        .map(|path| normalize_path_value(path))
        .collect::<Vec<_>>();
    out_of_scope.sort();
    out_of_scope.dedup();
    out_of_scope
}

pub(super) fn compute_target_file_hit_ratio(
    target_patterns: &[String],
    source_paths: &[String],
) -> f64 {
    let normalized_patterns = normalize_target_scope_patterns(target_patterns);
    if normalized_patterns.is_empty() {
        return 1.0;
    }
    if source_paths.is_empty() {
        return 0.0;
    }

    let normalized_sources = source_paths
        .iter()
        .map(|path| normalize_path_value(path))
        .collect::<Vec<_>>();
    let matched = normalized_patterns
        .iter()
        .filter(|pattern| {
            normalized_sources
                .iter()
                .any(|path| path_matches_target_scope(path, pattern))
        })
        .count();
    matched as f64 / normalized_patterns.len() as f64
}

// ── Work output artifact fingerprinting ──────────────────────────────────────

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

// ── Work change classification ───────────────────────────────────────────────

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

pub(super) fn summarize_head_range(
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

// ── Diff / review context ────────────────────────────────────────────────────

/// Phase 23: REVIEW 단계용 git diff 컨텍스트를 읽는다.
/// `git diff HEAD~1 --stat` + 주요 변경 내용을 `max_chars`로 제한해 반환한다.
pub(super) async fn read_review_diff_context(workdir: &Path, max_chars: usize) -> Option<String> {
    // --stat 요약
    let stat_out = Command::new("git")
        .args(["diff", "HEAD~1", "--stat", "--no-color"])
        .current_dir(workdir)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .await
        .ok()?;
    if !stat_out.status.success() {
        return None;
    }
    let stat_str = String::from_utf8_lossy(&stat_out.stdout);
    if stat_str.trim().is_empty() {
        return None;
    }

    // unified diff (처음 부분)
    let diff_out = Command::new("git")
        .args(["diff", "HEAD~1", "--unified=2", "--no-color"])
        .current_dir(workdir)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .await
        .ok()?;
    let diff_str = String::from_utf8_lossy(&diff_out.stdout);

    // stat + diff 결합, 최대 max_chars 제한
    let combined = format!(
        "## Diff stat\n{}\n## Diff content\n{}",
        stat_str.trim(),
        diff_str.trim()
    );
    Some(truncate_with_ellipsis(&combined, max_chars).to_string())
}

// ── Phase 37: REVIEW diff stat 전용 블록 ────────────────────────────────────

/// `git diff HEAD~1 --numstat` 결과를 파일별 +lines/-lines 통계로 반환한다 (Phase 37).
/// Phase 23의 전체 diff와 달리 숫자 통계만 반환해 REVIEW 프롬프트 최상단에 주입한다.
pub(super) async fn read_diff_stat_summary(workdir: &Path) -> Option<String> {
    let numstat_out = Command::new("git")
        .args(["diff", "HEAD~1", "--numstat", "--no-color"])
        .current_dir(workdir)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .await
        .ok()?;

    if !numstat_out.status.success() {
        return None;
    }

    let numstat = String::from_utf8_lossy(&numstat_out.stdout);
    let mut total_added: u64 = 0;
    let mut total_removed: u64 = 0;
    let mut file_lines: Vec<String> = Vec::new();

    for line in numstat.lines().take(30) {
        let parts: Vec<&str> = line.splitn(3, '\t').collect();
        if parts.len() < 3 {
            continue;
        }
        let added = parts[0].parse::<u64>().unwrap_or(0);
        let removed = parts[1].parse::<u64>().unwrap_or(0);
        let file_path = parts[2].trim();
        total_added += added;
        total_removed += removed;
        file_lines.push(format!("  +{added} -{removed}  {file_path}"));
    }

    if file_lines.is_empty() {
        return None;
    }

    Some(format!(
        "총 {}개 파일 변경 | 추가 +{total_added}줄 / 삭제 -{total_removed}줄\n{}",
        file_lines.len(),
        file_lines.join("\n")
    ))
}

// ── Phase 38: WORK stdout 검증 명령 자동 추출 ────────────────────────────────

/// WORK 단계 stdout에서 실행된 검증 명령어를 패턴 매칭으로 추출한다 (Phase 38).
/// `task.verification_commands`와 합산해 `save_learned_verifications`에 전달한다.
pub(super) fn extract_verified_commands_from_stdout(
    stdout: &str,
    base_commands: &[String],
) -> Vec<String> {
    // 알려진 테스트/빌드 커맨드 prefix 목록
    const CMD_PREFIXES: &[&str] = &[
        "cargo test",
        "cargo check",
        "cargo build",
        "cargo clippy",
        "npm test",
        "npm run test",
        "npm run build",
        "npm run check",
        "yarn test",
        "yarn build",
        "pytest",
        "python -m pytest",
        "make test",
        "make build",
        "uv run",
        "bun test",
        "bun run",
        "go test",
        "deno test",
    ];

    let mut found: Vec<String> = Vec::new();

    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.len() > 200 {
            continue;
        }
        // 쉘 프롬프트나 로그 접두사 제거 후 실제 명령어 추출
        let raw_cmd = trimmed.trim_start_matches(['$', '>', '#']).trim();
        for prefix in CMD_PREFIXES {
            if raw_cmd.starts_with(prefix) {
                let cmd = raw_cmd.to_string();
                if !found.contains(&cmd) {
                    found.push(cmd);
                }
                break;
            }
        }
        if found.len() >= 5 {
            break;
        }
    }

    // base_commands(task.verification_commands)도 포함
    for cmd in base_commands {
        let cmd = cmd.trim().to_string();
        if !cmd.is_empty() && !found.contains(&cmd) {
            found.push(cmd);
        }
    }

    found.truncate(10);
    found
}

// ── Tests ────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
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

    #[test]
    fn collect_out_of_scope_source_paths_matches_glob_and_exact_paths() {
        let changed = vec![
            "web/src/app/routes/dashboard.tsx".to_string(),
            "mcp-server/src/application/usecases/runtime_control.rs".to_string(),
            "README.md".to_string(),
        ];
        let scope = vec![
            "web/src/**".to_string(),
            "mcp-server/src/application/usecases/runtime_control.rs".to_string(),
        ];
        let out = collect_out_of_scope_source_paths(&changed, &scope);
        assert_eq!(out, vec!["README.md".to_string()]);
    }

    #[test]
    fn collect_out_of_scope_source_paths_detects_runtime_control_web_deviation() {
        let changed = vec![
            "mcp-server/src/application/usecases/runtime_control.rs".to_string(),
            "web/src/features/runtime-control/api/runtime-api.ts".to_string(),
            "web/src/features/runtime-control/model/runtime-types.ts".to_string(),
        ];
        let scope = vec![
            "mcp-server/src/application/dto/runtime.rs".to_string(),
            "mcp-server/src/application/usecases/runtime_control.rs".to_string(),
            "mcp-server/src/application/usecases/runtime_control/auto_stage_executor.rs"
                .to_string(),
            "mcp-server/src/application/usecases/runtime_control/reporting.rs".to_string(),
        ];

        let out = collect_out_of_scope_source_paths(&changed, &scope);
        assert_eq!(
            out,
            vec![
                "web/src/features/runtime-control/api/runtime-api.ts".to_string(),
                "web/src/features/runtime-control/model/runtime-types.ts".to_string()
            ]
        );
    }

    #[test]
    fn compute_target_file_hit_ratio_supports_glob_patterns() {
        let changed = vec![
            "web/src/app/routes/dashboard.tsx".to_string(),
            "mcp-server/src/application/usecases/runtime_control.rs".to_string(),
        ];
        let targets = vec![
            "web/src/**".to_string(),
            "mcp-server/src/application/usecases/runtime_control.rs".to_string(),
            "web/src/features/runtime-control/**".to_string(),
        ];
        let ratio = compute_target_file_hit_ratio(&targets, &changed);
        assert!((ratio - (2.0 / 3.0)).abs() < f64::EPSILON);
    }
}
