use std::path::{Path, PathBuf};

use chrono::Utc;
use tokio::fs;

use crate::{
    application::{errors::ApplicationError, ports::outbound::RuntimeUserAgent},
    domain::runtime::{
        context_budget_policy::runtime_context_budget, entities::WorkTask,
        rag_context_policy::truncate_with_ellipsis,
    },
};

const RUNTIME_STDOUT_CAPTURE_FILE: &str = "_runtime-stream.log";

pub(super) fn stage_history_subdirectory(stage: &str) -> Option<&'static str> {
    match stage {
        "PLAN" => Some("plans"),
        "WORK" | "COMPOUND" => Some("solutions"),
        "REVIEW" => Some("reviews"),
        _ => None,
    }
}

fn yaml_quoted(value: &str) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| "\"\"".to_string())
}

async fn list_output_artifact_files(output_dir: &Path) -> Vec<String> {
    let mut files = Vec::new();
    let mut pending_dirs = vec![output_dir.to_path_buf()];

    while let Some(current_dir) = pending_dirs.pop() {
        let mut entries = match fs::read_dir(&current_dir).await {
            Ok(value) => value,
            Err(_) => continue,
        };

        loop {
            let next = match entries.next_entry().await {
                Ok(value) => value,
                Err(_) => break,
            };
            let Some(entry) = next else {
                break;
            };
            let path = entry.path();
            let file_type = match entry.file_type().await {
                Ok(value) => value,
                Err(_) => continue,
            };
            if file_type.is_dir() {
                pending_dirs.push(path);
                continue;
            }
            if !file_type.is_file() {
                continue;
            }

            if path
                .file_name()
                .is_some_and(|name| name == RUNTIME_STDOUT_CAPTURE_FILE)
            {
                continue;
            }

            if let Ok(relative) = path.strip_prefix(output_dir) {
                files.push(relative.to_string_lossy().replace('\\', "/"));
            }
        }
    }

    files.sort();
    files
}

pub(super) async fn archive_stage_record_to_history(
    workdir: &Path,
    task: &WorkTask,
    stage: &str,
    selected_agents: &[RuntimeUserAgent],
    operating_mode: &str,
    policy_hash: &str,
) -> Result<Option<PathBuf>, ApplicationError> {
    let Some(history_subdir) = stage_history_subdirectory(stage) else {
        return Ok(None);
    };

    let stage_lower = stage.to_lowercase();
    let now = Utc::now();
    let date = now.format("%Y-%m-%d").to_string();
    let timestamp_slug = now.format("%Y%m%d-%H%M%S%3f").to_string();
    let history_root = workdir
        .join(".agentCompany")
        .join("knowledge-base")
        .join("history")
        .join(history_subdir);
    fs::create_dir_all(&history_root).await?;

    let file_name = format!("{}-{}-{}.md", timestamp_slug, task.work_id, stage_lower);
    let history_path = history_root.join(file_name);

    let author = if selected_agents.len() == 1 {
        selected_agents[0].id.clone()
    } else if selected_agents.is_empty() {
        "system".to_string()
    } else {
        "multi-agent".to_string()
    };
    let operating_mode_tag = operating_mode.trim().to_lowercase();

    let mut markdown = String::new();
    markdown.push_str("---\n");
    markdown.push_str(&format!("date: {}\n", yaml_quoted(&date)));
    markdown.push_str(&format!("author: {}\n", yaml_quoted(&author)));
    markdown.push_str(&format!("cycle: {}\n", yaml_quoted(stage)));
    markdown.push_str(&format!("goal_id: {}\n", yaml_quoted(&task.work_id)));
    markdown.push_str("status: \"completed\"\n");
    markdown.push_str("tags:\n");
    markdown.push_str("  - \"runtime-auto-archive\"\n");
    markdown.push_str(&format!("  - {}\n", yaml_quoted(&stage_lower)));
    markdown.push_str(&format!("  - {}\n", yaml_quoted(&operating_mode_tag)));
    markdown.push_str("---\n\n");

    markdown.push_str(&format!(
        "# {} {} 기록\n\n",
        task.work_id,
        stage.trim().to_uppercase()
    ));
    markdown.push_str(&format!(
        "- taskTitle: {}\n",
        task.title.replace('\n', " ").trim()
    ));
    markdown.push_str(&format!(
        "- riskLevel: {}\n",
        super::normalize_task_risk(task)
    ));
    markdown.push_str(&format!("- operatingMode: {}\n", operating_mode));
    markdown.push_str(&format!("- policyHash: {}\n", policy_hash));
    markdown.push_str(&format!("- archivedAt: {}\n\n", now.to_rfc3339()));

    if selected_agents.is_empty() {
        markdown.push_str("## Agents\n\n- system\n\n");
    } else {
        markdown.push_str("## Agents\n\n");
        for agent in selected_agents {
            markdown.push_str(&format!("- `{}` ({})\n", agent.id, agent.org_level));
        }
        markdown.push('\n');
    }

    let history_excerpt_limit = selected_agents
        .iter()
        .map(|agent| {
            runtime_context_budget(agent.org_level.as_str(), stage).history_output_excerpt_max_chars
        })
        .max()
        .unwrap_or_else(|| runtime_context_budget("lead", stage).history_output_excerpt_max_chars);

    let mut wrote_agent_artifacts = false;
    for agent in selected_agents {
        let output_dir = workdir
            .join(".agentCompany")
            .join("work")
            .join(&task.work_id)
            .join(stage_lower.as_str())
            .join(&agent.id);
        if !output_dir.exists() {
            continue;
        }
        wrote_agent_artifacts = true;

        markdown.push_str(&format!("## Artifact `{}`\n\n", agent.id));

        let artifact_files = list_output_artifact_files(&output_dir).await;
        if artifact_files.is_empty() {
            markdown.push_str("- files: (none)\n\n");
        } else {
            markdown.push_str("### Files\n\n");
            for file in artifact_files {
                markdown.push_str(&format!("- `{}`\n", file));
            }
            markdown.push('\n');
        }

        let output_path = output_dir.join("output.md");
        let output_excerpt = match fs::read_to_string(&output_path).await {
            Ok(value) => {
                let trimmed = value.trim();
                if trimmed.is_empty() {
                    None
                } else {
                    Some(truncate_with_ellipsis(trimmed, history_excerpt_limit))
                }
            }
            Err(_) => None,
        };
        if let Some(text) = output_excerpt {
            markdown.push_str("### output.md (excerpt)\n\n");
            markdown.push_str("```text\n");
            markdown.push_str(&text);
            if !text.ends_with('\n') {
                markdown.push('\n');
            }
            markdown.push_str("```\n\n");
        } else {
            markdown.push_str("### output.md\n\n- not found or empty\n\n");
        }
    }

    if !wrote_agent_artifacts {
        markdown.push_str("## Artifacts\n\n- outputDir artifact not found for this stage.\n");
    }

    fs::write(&history_path, markdown).await?;
    Ok(Some(history_path))
}

/// work_id에 해당하는 모든 history 파일(plans/solutions/reviews)을 수집한다.
pub(super) async fn collect_history_files_for_work(
    workdir: &Path,
    work_id: &str,
) -> Vec<(String, String)> {
    let history_root = workdir
        .join(".agentCompany")
        .join("knowledge-base")
        .join("history");

    let subdirs = ["plans", "solutions", "reviews"];
    let mut result = Vec::new();

    for subdir in &subdirs {
        let dir = history_root.join(subdir);
        if !dir.exists() {
            continue;
        }

        let mut entries = match fs::read_dir(&dir).await {
            Ok(e) => e,
            Err(_) => continue,
        };

        loop {
            let entry = match entries.next_entry().await {
                Ok(Some(e)) => e,
                _ => break,
            };
            let file_name = entry.file_name().to_string_lossy().to_string();
            if !file_name.ends_with(".md") || file_name == "README.md" {
                continue;
            }
            if !file_name.contains(work_id) {
                continue;
            }
            if let Ok(content) = fs::read_to_string(entry.path()).await {
                result.push((file_name, content));
            }
        }
    }

    result.sort_by(|a, b| a.0.cmp(&b.0));
    result
}

/// 마크다운 요약 파일에서 제목을 추출한다.
/// YAML 프론트매터 title 필드 → 첫 번째 H1 → work_id 순으로 폴백한다.
pub(super) fn extract_summary_title(content: &str, work_id: &str) -> String {
    if content.starts_with("---")
        && let Some(front) = content.split("---").nth(1)
    {
        for line in front.lines() {
            if let Some(rest) = line.strip_prefix("title:") {
                let t = rest.trim().trim_matches('"').trim_matches('\'').trim();
                if !t.is_empty() {
                    return t.to_string();
                }
            }
        }
    }

    for line in content.lines() {
        if let Some(rest) = line.strip_prefix("# ") {
            let t = rest.trim();
            if !t.is_empty() {
                return t.to_string();
            }
        }
    }
    work_id.to_string()
}

// ─── 내부 파싱 헬퍼 ────────────────────────────────────────────────────────

/// 마크다운 내 ```text … ``` 블록 내용을 모두 추출한다.
fn extract_text_code_blocks(content: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut in_block = false;
    let mut current = String::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if !in_block && trimmed == "```text" {
            in_block = true;
            current.clear();
        } else if in_block && trimmed == "```" {
            in_block = false;
            let body = current.trim().to_string();
            if !body.is_empty() {
                blocks.push(body);
            }
            current.clear();
        } else if in_block {
            current.push_str(line);
            current.push('\n');
        }
    }
    blocks
}

/// 섹션 헤더 이름 목록 중 하나와 일치하는지 확인한다.
/// 줄 앞뒤의 `**`, `##`, 공백을 제거해 비교한다.
fn matches_section_header(line: &str, names: &[&str]) -> bool {
    let clean = line
        .trim()
        .trim_matches('#')
        .trim()
        .trim_matches('*')
        .trim();
    names.iter().any(|&n| clean == n || clean.starts_with(n))
}

/// 텍스트 블록에서 특정 섹션의 `-` 불릿 항목을 추출한다.
/// 마지막으로 발견된 섹션의 항목만 반환한다.
fn extract_bullet_section(text: &str, section_names: &[&str]) -> Vec<String> {
    const SECTION_STOPS: &[&str] = &[
        "변경 요약",
        "변경 파일 목록",
        "실행/검증",
        "남은 리스크",
        "달성한 성과",
        "비즈니스 의미",
        "주요 결정",
        "다음 권장",
    ];
    let mut items: Vec<String> = Vec::new();
    let mut capturing = false;

    for line in text.lines() {
        if matches_section_header(line, section_names) {
            capturing = true;
            items.clear(); // 마지막 섹션 기준
            continue;
        }
        if capturing && matches_section_header(line, SECTION_STOPS) {
            // 다음 섹션 헤더 → 수집 종료
            if !matches_section_header(line, section_names) {
                capturing = false;
            }
            continue;
        }
        if capturing {
            let trimmed = line.trim();
            // 들여쓰기 연속 불릿 또는 일반 불릿
            let content = if let Some(rest) = trimmed.strip_prefix("- ") {
                rest.trim()
            } else if let Some(rest) = trimmed.strip_prefix("* ") {
                rest.trim()
            } else {
                continue;
            };
            // 파일 경로 줄 제외 (보고서 가독성)
            if content.len() > 8
                && !content.starts_with('[')
                && !content.starts_with('`')
                && !content.contains("Users/")
                && !content.contains(".agentCompany/")
            {
                // 마크다운 링크 제거: [text](url) → text
                let clean = {
                    let mut s = String::new();
                    let mut rest = content;
                    while let Some(lb) = rest.find('[') {
                        s.push_str(&rest[..lb]);
                        rest = &rest[lb + 1..];
                        if let Some(rb) = rest.find("](") {
                            let text = &rest[..rb];
                            rest = &rest[rb + 2..];
                            if let Some(end) = rest.find(')') {
                                rest = &rest[end + 1..];
                            }
                            s.push_str(text);
                        } else {
                            s.push('[');
                        }
                    }
                    s.push_str(rest);
                    s
                };
                let clean = clean.trim().trim_end_matches('.').to_string();
                if !clean.is_empty() {
                    items.push(clean);
                }
            }
        }
    }
    items
}

/// 텍스트에서 "XX passed" 형태의 테스트 통과 요약을 찾는다.
fn extract_test_pass_lines(text: &str) -> Vec<String> {
    let mut results = Vec::new();
    for line in text.lines() {
        let l = line.trim();
        if l.contains("passed")
            && (l.contains("cargo") || l.contains("test") || l.contains("pytest"))
        {
            // 괄호 안 "N passed" 형태 추출
            if let Some(start) = l.find('(')
                && let Some(end) = l[start..].find(')')
            {
                let inner = l[start + 1..start + end].trim().to_string();
                if inner.contains("passed") {
                    results.push(inner);
                    continue;
                }
            }
            results.push(l.to_string());
        }
    }
    results
}

// ─── 공개 함수 ─────────────────────────────────────────────────────────────

/// ANTHROPIC_API_KEY 가 없을 때 사용하는 템플릿 기반 요약본을 생성한다.
/// 기록 파일(```text``` 블록)에서 변경 요약·리스크·테스트 결과를 파싱해 실제 내용을 채운다.
pub(super) fn build_template_summary(
    work_id: &str,
    task_title: &str,
    history_files: &[(String, String)],
) -> String {
    let now = Utc::now();
    let date = now.format("%Y-%m-%d").to_string();

    let mut change_bullets: Vec<String> = Vec::new();
    let mut risk_bullets: Vec<String> = Vec::new();
    let mut test_pass_lines: Vec<String> = Vec::new();
    // COMPOUND 단계 변경 요약을 한 줄 요약으로 우선 사용
    let mut compound_first_bullet: Option<String> = None;

    for (name, content) in history_files {
        let is_compound = name.contains("-compound.md");
        let blocks = extract_text_code_blocks(content);
        for block in &blocks {
            let changes = extract_bullet_section(block, &["변경 요약", "**변경 요약**"]);
            if is_compound && compound_first_bullet.is_none() {
                compound_first_bullet = changes.first().cloned();
            }
            change_bullets.extend(changes);

            let risks = extract_bullet_section(block, &["남은 리스크", "**남은 리스크**"]);
            risk_bullets.extend(risks);

            test_pass_lines.extend(extract_test_pass_lines(block));
        }
    }

    // 중복 제거
    change_bullets.dedup();
    risk_bullets.dedup();
    test_pass_lines.dedup();

    // ── 한 줄 요약 ──
    let one_line = compound_first_bullet
        .as_deref()
        .or_else(|| change_bullets.first().map(String::as_str))
        .map(|s| {
            // 너무 길면 첫 문장만
            s.split('.').next().unwrap_or(s).trim().to_string()
        })
        .unwrap_or_else(|| format!("{} 작업이 완료되었습니다.", task_title));

    // ── 달성한 성과 ──
    let achievements = if change_bullets.is_empty() {
        "PLAN → WORK → REVIEW → COMPOUND 사이클을 완주했습니다.".to_string()
    } else {
        let mut lines: Vec<String> = change_bullets
            .iter()
            .take(6)
            .map(|b| format!("- {}", b))
            .collect();
        if !test_pass_lines.is_empty() {
            lines.push(format!(
                "- 자동화 테스트 통과: {}",
                test_pass_lines
                    .iter()
                    .take(3)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
            ));
        }
        lines.join("\n")
    };

    // ── 어려웠던 점 ──
    let difficulties = if risk_bullets.is_empty() {
        "특이사항 없음".to_string()
    } else {
        risk_bullets
            .iter()
            .take(3)
            .map(|b| format!("- {}", b))
            .collect::<Vec<_>>()
            .join("\n")
    };

    // ── 다음 권장 행동 ──
    let next_actions = if risk_bullets.is_empty() {
        "작업 결과물을 검토한 후 다음 지시사항을 내려주세요.".to_string()
    } else {
        risk_bullets
            .iter()
            .map(|b| format!("- {}", b))
            .collect::<Vec<_>>()
            .join("\n")
    };

    // ── 마크다운 조립 ──
    let mut md = String::new();
    md.push_str("---\n");
    md.push_str(&format!("date: \"{}\"\n", date));
    md.push_str(&format!("work_id: \"{}\"\n", work_id));
    md.push_str(&format!("title: {}\n", yaml_quoted(task_title)));
    md.push_str("tags:\n  - cycle-summary\n  - auto-extract\n---\n\n");
    md.push_str(&format!("# CEO 작업 보고서: {}\n\n", task_title));
    md.push_str(&format!(
        "**작업 ID**: `{}`  \n**작성일**: {}  \n\n",
        work_id, date
    ));

    md.push_str(&format!("## 한 줄 요약\n\n{}\n\n", one_line));
    md.push_str(&format!("## 달성한 성과\n\n{}\n\n", achievements));
    md.push_str(
        "## 비즈니스 의미\n\n이 작업의 성과가 시스템 안정성·운영 효율·사용자 경험에 기여합니다. \
         상세 근거는 달성한 성과 항목을 참고하세요.\n\n",
    );
    md.push_str(
        "## 주요 결정 사항\n\nPLAN → WORK → REVIEW → COMPOUND 사이클을 거쳐 \
         에이전트가 자율적으로 계획·실행·검토·통합을 완수했습니다.\n\n",
    );
    md.push_str(&format!("## 어려웠던 점\n\n{}\n\n", difficulties));
    md.push_str(&format!("## 다음 권장 행동\n\n{}\n\n", next_actions));

    md
}
