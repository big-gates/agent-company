use std::path::Path;

use tokio::{process::Command, sync::broadcast};

use crate::domain::runtime::rag_context_policy::truncate_with_ellipsis;

// ── Phase 40: WORK 진행률 이벤트 스트리밍 ────────────────────────────────────

/// WORK 단계 완료 후 stdout 캡처 파일을 분석해 진행 이벤트를 WebSocket으로 방출한다 (Phase 40).
/// 파일 변경·테스트 결과·오류 감지 패턴을 인식해 summary 이벤트를 전송한다.
pub(super) async fn emit_work_progress_events(
    push_tx: &broadcast::Sender<super::WsPushEvent>,
    workdir_string: &str,
    agent_id: &str,
    stdout_capture_path: &Path,
) {
    let Ok(content) = tokio::fs::read_to_string(stdout_capture_path).await else {
        return;
    };

    if content.trim().is_empty() {
        return;
    }

    let mut file_events: Vec<String> = Vec::new();
    let mut test_events: Vec<String> = Vec::new();
    let mut error_events: Vec<String> = Vec::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        // 파일 생성/수정 감지
        if (trimmed.contains("Writing")
            || trimmed.contains("Created")
            || trimmed.contains("Modified")
            || trimmed.contains("Wrote")
            || trimmed.contains("Saved"))
            && (trimmed.contains('/') || trimmed.contains('.'))
        {
            let summary = truncate_with_ellipsis(trimmed, 100).to_string();
            if !file_events.contains(&summary) {
                file_events.push(summary);
            }
        }
        // 테스트 통과 감지
        else if trimmed.contains("test result: ok")
            || trimmed.contains("tests passed")
            || trimmed.contains("All tests passed")
            || trimmed.contains("PASSED")
            || (trimmed.contains("✓") && !trimmed.contains("error"))
        {
            let summary = truncate_with_ellipsis(trimmed, 100).to_string();
            if !test_events.contains(&summary) {
                test_events.push(summary);
            }
        }
        // 오류 감지
        else if trimmed.starts_with("error[")
            || trimmed.starts_with("error:")
            || trimmed.contains("FAILED")
            || (trimmed.contains("✗") && !trimmed.is_empty())
        {
            let summary = truncate_with_ellipsis(trimmed, 100).to_string();
            if !error_events.contains(&summary) {
                error_events.push(summary);
            }
        }

        if file_events.len() + test_events.len() + error_events.len() >= 20 {
            break;
        }
    }

    // 파일 변경 이벤트 (최대 5개 요약)
    if !file_events.is_empty() {
        let summary = format!(
            "[Phase 40] 파일 변경 {} 건: {}",
            file_events.len(),
            file_events
                .iter()
                .take(3)
                .cloned()
                .collect::<Vec<_>>()
                .join(" | ")
        );
        super::push_agent_stream_message(
            push_tx,
            workdir_string,
            agent_id,
            "work-progress",
            "system",
            summary,
        );
    }

    // 테스트 결과 이벤트
    if !test_events.is_empty() {
        let summary = format!(
            "[Phase 40] 테스트 통과 {} 건: {}",
            test_events.len(),
            test_events.first().map(|s| s.as_str()).unwrap_or("")
        );
        super::push_agent_stream_message(
            push_tx,
            workdir_string,
            agent_id,
            "work-progress",
            "system",
            summary,
        );
    }

    // 오류 이벤트 (있는 경우)
    if !error_events.is_empty() {
        let summary = format!(
            "[Phase 40] 오류 감지 {} 건: {}",
            error_events.len(),
            error_events.first().map(|s| s.as_str()).unwrap_or("")
        );
        super::push_agent_stream_message(
            push_tx,
            workdir_string,
            agent_id,
            "work-progress",
            "system",
            summary,
        );
    }
}

// ── Phase 47: WORK stdout 라인 스트리밍 ───────────────────────────────────────

/// WORK 단계 완료 후 stdout 캡처에서 의미 있는 라인을 필터링해 WebSocket으로 전송한다 (Phase 47).
/// 함수/타입 선언, 오류, 경고, 테스트 결과, 빌드 명령 관련 라인을 최대 30개 추출한다.
pub(super) async fn stream_work_stdout_lines(
    push_tx: &broadcast::Sender<super::WsPushEvent>,
    workdir: &str,
    agent_id: &str,
    stdout_capture_path: &Path,
) {
    let Ok(stdout) = tokio::fs::read_to_string(stdout_capture_path).await else {
        return;
    };

    if stdout.trim().is_empty() {
        return;
    }

    let mut meaningful_lines: Vec<String> = Vec::new();

    for line in stdout.lines() {
        let trimmed = line.trim();
        // skip blank / very short
        if trimmed.len() < 5 {
            continue;
        }
        // meaningful content keywords / extensions
        let is_meaningful = trimmed.contains("fn ")
            || trimmed.contains("pub ")
            || trimmed.contains("impl ")
            || trimmed.contains("struct ")
            || trimmed.contains("mod ")
            || trimmed.contains("use ")
            || trimmed.to_lowercase().contains("error")
            || trimmed.to_lowercase().contains("warning")
            || trimmed.to_lowercase().contains("test")
            || trimmed.contains("PASS")
            || trimmed.contains("FAIL")
            || trimmed.eq_ignore_ascii_case("ok")
            || trimmed.to_lowercase().contains("cargo")
            || trimmed.to_lowercase().contains("npm")
            || trimmed.to_lowercase().contains("pytest")
            || trimmed.ends_with(".rs")
            || trimmed.ends_with(".ts")
            || trimmed.ends_with(".tsx")
            || trimmed.ends_with(".py")
            || trimmed.contains(".rs:")
            || trimmed.contains(".ts:")
            || trimmed.contains(".tsx:")
            || trimmed.contains(".py:");

        if is_meaningful {
            meaningful_lines.push(truncate_with_ellipsis(trimmed, 120).to_string());
        }
        if meaningful_lines.len() >= 30 {
            break;
        }
    }

    if meaningful_lines.is_empty() {
        return;
    }

    let payload = serde_json::json!({
        "type": "work:stdout-stream",
        "workdir": workdir,
        "agentId": agent_id,
        "lines": meaningful_lines,
        "timestamp": chrono::Utc::now().to_rfc3339(),
    });
    let _ = push_tx.send(super::WsPushEvent {
        workdir: Some(workdir.to_string()),
        payload,
    });
}

// ── Phase 48: COMPOUND 병합 충돌 자동 감지 ────────────────────────────────────

/// COMPOUND 단계에서 git status를 확인해 병합 충돌이 있으면 해결 힌트를 반환한다 (Phase 48).
/// stdout에서도 충돌 마커(<<<<<<<, =======, >>>>>>>)를 검사한다.
pub(super) async fn detect_and_hint_merge_conflicts(
    workdir: &Path,
    stdout: &str,
) -> Option<String> {
    // git status --short 실행
    let git_status = tokio::process::Command::new("git")
        .args(["status", "--short"])
        .current_dir(workdir)
        .output()
        .await
        .ok()?;

    let status_output = String::from_utf8_lossy(&git_status.stdout).to_string();

    // 충돌 파일 감지 (UU, AA, DD, AU, UA 접두사)
    let mut conflicted_files: Vec<String> = Vec::new();
    for line in status_output.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("UU ")
            || trimmed.starts_with("AA ")
            || trimmed.starts_with("DD ")
            || trimmed.starts_with("AU ")
            || trimmed.starts_with("UA ")
        {
            let file_name = trimmed[3..].trim().to_string();
            if !file_name.is_empty() {
                conflicted_files.push(file_name);
            }
        }
    }

    // stdout에서 충돌 마커 확인
    let stdout_has_conflict_markers =
        stdout.contains("<<<<<<<") || stdout.contains("=======") || stdout.contains(">>>>>>>");

    if conflicted_files.is_empty() && !stdout_has_conflict_markers {
        return None;
    }

    let files_list = if conflicted_files.is_empty() {
        "(stdout에서 충돌 마커 감지됨, 파일 불명)".to_string()
    } else {
        conflicted_files
            .iter()
            .take(5)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ")
    };

    Some(format!(
        "[병합 충돌 감지됨]\n\
        충돌 파일: {files_list}\n\
        해결 방법:\n\
        1. git checkout --theirs <file> 또는 git checkout --ours <file>\n\
        2. 충돌 마커(<<<<<<<, =======, >>>>>>>) 수동 제거\n\
        3. git add <file> && git commit -m \"fix: resolve merge conflicts\""
    ))
}

// ── Phase 51: PLAN 신뢰도 기반 WORK 타임아웃 조정 ────────────────────────────

/// PLAN 신뢰도 점수를 읽어 WORK 단계 타임아웃을 조정한다 (Phase 51).
/// - 신뢰도 < 40 (불확실한 계획): 기본값 × 1.5 (더 많은 시간 허용)
/// - 신뢰도 >= 70 (확실한 계획): 기본값 × 0.8 (빠른 실행)
/// - 그 외: 기본값 유지
pub(super) async fn adjust_timeout_for_confidence(
    base_ms: u64,
    workdir: &std::path::Path,
    work_id: &str,
) -> u64 {
    let conf_path = workdir
        .join(".agentCompany")
        .join("work")
        .join(work_id)
        .join("plan-confidence.json");

    let Ok(raw) = tokio::fs::read_to_string(&conf_path).await else {
        return base_ms;
    };

    let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return base_ms;
    };

    let confidence = val
        .get("confidenceScore")
        .and_then(|v| v.as_u64())
        .unwrap_or(50);

    if confidence < 40 {
        // 불확실한 계획 → 여유 시간 부여 (최대 30분)
        (base_ms * 3 / 2).min(30 * 60 * 1000)
    } else if confidence >= 70 {
        // 확실한 계획 → 타임아웃 단축 (최소 30초)
        (base_ms * 4 / 5).max(30_000)
    } else {
        base_ms
    }
}

/// Phase 55: COMPOUND Auto PR Creation via `gh` CLI.
///
/// After a successful COMPOUND stage, if the workdir is a git repo and `gh` is available,
/// this function attempts to create a pull request and returns the PR URL on success.
/// All errors are silently swallowed — returns None without panicking.
pub(super) async fn maybe_create_pr(
    workdir: &Path,
    work_id: &str,
    directive_text: &str,
) -> Option<String> {
    // 1. Check that `gh` binary is available.
    let gh_check = Command::new("which").arg("gh").output().await.ok()?;
    if !gh_check.status.success() {
        return None;
    }

    // 2. Verify workdir is a git repository (look for .git).
    let git_dir = workdir.join(".git");
    if !git_dir.exists() {
        return None;
    }

    // 3. Get current branch name.
    let branch_output = Command::new("git")
        .args([
            "-C",
            &workdir.to_string_lossy(),
            "rev-parse",
            "--abbrev-ref",
            "HEAD",
        ])
        .output()
        .await
        .ok()?;
    if !branch_output.status.success() {
        return None;
    }
    let branch = String::from_utf8_lossy(&branch_output.stdout)
        .trim()
        .to_string();

    // 4. Skip if already on main/master — no PR needed.
    if branch == "main" || branch == "master" || branch.is_empty() || branch == "HEAD" {
        return None;
    }

    // 5. Build PR title from the directive text (first 60 chars).
    let title_base = directive_text
        .lines()
        .next()
        .unwrap_or(directive_text)
        .trim();
    let title = if title_base.len() > 60 {
        format!("{}...", &title_base[..57])
    } else {
        title_base.to_string()
    };
    let pr_title = format!("feat: {}", title);
    let pr_body = format!(
        "Auto-generated by agentCompany work cycle {}\n\nBranch: {}",
        work_id, branch
    );

    // 6. Run gh pr create.
    let output = Command::new("gh")
        .args([
            "pr", "create", "--title", &pr_title, "--body", &pr_body, "--head", &branch,
        ])
        .current_dir(workdir)
        .output()
        .await
        .ok()?;

    if !output.status.success() {
        return None;
    }

    // 7. Return the PR URL from stdout.
    let pr_url = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if pr_url.is_empty() {
        None
    } else {
        Some(pr_url)
    }
}

// ── Phase 58: WORK 단계 중간 스냅샷 ──────────────────────────────────────────

/// Phase 58: WORK CLI 실행 후 stdout을 스냅샷 파일로 저장한다.
/// 재시도 시 이 파일을 읽어 이전 실행 컨텍스트를 프롬프트에 주입한다.
pub(super) async fn save_work_snapshot(workdir: &Path, work_id: &str, stdout_capture_path: &Path) {
    let Ok(content) = tokio::fs::read_to_string(stdout_capture_path).await else {
        return;
    };
    if content.trim().is_empty() {
        return;
    }
    let snap_dir = workdir
        .join(".agentCompany")
        .join("work")
        .join(work_id)
        .join("snapshots");
    let _ = tokio::fs::create_dir_all(&snap_dir).await;
    let ts = chrono::Utc::now().format("%Y%m%d-%H%M%S");
    let path = snap_dir.join(format!("work-{}.txt", ts));
    // Truncate to last 8000 chars to avoid huge files
    let truncated = if content.len() > 8_000 {
        &content[content.len() - 8_000..]
    } else {
        &content
    };
    let _ = tokio::fs::write(&path, truncated).await;
}

/// Phase 58: 가장 최근 WORK 스냅샷을 로드하여 이전 실행 컨텍스트 블록을 반환한다.
pub(super) async fn load_last_work_snapshot(workdir: &Path, work_id: &str) -> Option<String> {
    let snap_dir = workdir
        .join(".agentCompany")
        .join("work")
        .join(work_id)
        .join("snapshots");
    let mut entries = tokio::fs::read_dir(&snap_dir).await.ok()?;
    let mut files: Vec<String> = Vec::new();
    while let Ok(Some(entry)) = entries.next_entry().await {
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with("work-") && name.ends_with(".txt") {
            files.push(name);
        }
    }
    if files.is_empty() {
        return None;
    }
    // sort by name (timestamp prefix), take last
    files.sort();
    let last_file = files.last()?;
    let path = snap_dir.join(last_file);
    let content = tokio::fs::read_to_string(&path).await.ok()?;
    let trimmed = content.trim();
    if trimmed.is_empty() {
        return None;
    }
    let excerpt = truncate_with_ellipsis(trimmed, 3_000);
    Some(format!(
        "[이전 실행 스냅샷 — 마지막 WORK 출력, 재시도 참고]\n{}",
        excerpt
    ))
}

// ── Phase 60: WORK stdout 진행률 감지 ────────────────────────────────────────

/// Phase 60: stdout 라인에서 진행률 퍼센트를 추출한다.
/// 지원 패턴:
///   - "[N/M]" or "(N/M)" → N/M*100 %
///   - "Step N of M" / "step N/M" → N/M*100 %
///   - "NN%" 또는 "NN %" → NN
pub(super) fn detect_progress_percent(line: &str) -> Option<u8> {
    // Pattern: NN% or NN %
    {
        let mut last_pct: Option<u8> = None;
        for token in line.split_whitespace() {
            let token = token.trim_end_matches('%');
            if let Ok(n) = token.parse::<u8>() {
                if line.contains('%') && n <= 100 {
                    last_pct = Some(n);
                }
            }
        }
        if let Some(pct) = last_pct {
            return Some(pct);
        }
    }

    // Pattern: [N/M] or (N/M)
    for (open, close) in [('[', ']'), ('(', ')')] {
        if let Some(start) = line.find(open) {
            if let Some(end) = line[start + 1..].find(close) {
                let inner = &line[start + 1..start + 1 + end];
                if let Some((a, b)) = inner.split_once('/') {
                    if let (Ok(n), Ok(d)) = (a.trim().parse::<u64>(), b.trim().parse::<u64>()) {
                        if d > 0 && n <= d {
                            return Some(((n * 100) / d).min(100) as u8);
                        }
                    }
                }
            }
        }
    }

    // Pattern: "Step N of M" / "step N of M"
    let lower = line.to_lowercase();
    if lower.contains("step") && lower.contains(" of ") {
        let parts: Vec<&str> = lower.split_whitespace().collect();
        for i in 0..parts.len().saturating_sub(2) {
            if parts[i] == "step" {
                if let Ok(n) = parts
                    .get(i + 1)
                    .unwrap_or(&"")
                    .trim_end_matches(':')
                    .parse::<u64>()
                {
                    if parts.get(i + 2) == Some(&"of") {
                        if let Ok(d) = parts.get(i + 3).unwrap_or(&"").parse::<u64>() {
                            if d > 0 && n <= d {
                                return Some(((n * 100) / d).min(100) as u8);
                            }
                        }
                    }
                }
            }
        }
    }

    None
}

/// Phase 60: WORK stdout에서 진행률 패턴을 감지하고 WebSocket으로 progress 이벤트를 방출한다.
/// `stream = "progress"`, `line = "PROGRESS:{pct}:{desc}"` 형식으로 `runtime:log` 이벤트를 전송한다.
/// 중복 퍼센트는 건너뛰며 최대 20개 이벤트로 제한한다.
pub(super) async fn emit_progress_events_from_stdout(
    push_tx: &broadcast::Sender<super::WsPushEvent>,
    workdir: &str,
    work_id: &str,
    stdout_capture_path: &Path,
) {
    let Ok(stdout) = tokio::fs::read_to_string(stdout_capture_path).await else {
        return;
    };
    if stdout.trim().is_empty() {
        return;
    }

    let mut emitted_count = 0usize;
    let mut last_pct: Option<u8> = None;

    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(pct) = detect_progress_percent(trimmed) {
            // Skip if same percentage as last emitted (avoid duplicate noise)
            if last_pct == Some(pct) {
                continue;
            }
            last_pct = Some(pct);

            // Truncate description to keep event compact
            let desc = truncate_with_ellipsis(trimmed, 120);
            let message = format!("PROGRESS:{}:{}", pct, desc);

            let payload = serde_json::json!({
                "type": "runtime:log",
                "data": {
                    "workdir": workdir,
                    "stream": "progress",
                    "line": message,
                    "workId": work_id,
                    "timestamp": chrono::Utc::now().to_rfc3339(),
                }
            });
            let _ = push_tx.send(super::WsPushEvent {
                workdir: Some(workdir.to_string()),
                payload,
            });

            emitted_count += 1;
            if emitted_count >= 20 {
                break;
            }
        }
    }
}
