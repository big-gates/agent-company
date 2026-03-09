use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    process::Stdio,
};

use tokio::{fs, process::Command};

use crate::{application::ports::outbound::RuntimeUserAgent, domain::runtime::entities::WorkTask};

use super::quality_scoring::ParsedPlan;
use super::work_classification::{
    normalize_path_value, normalize_target_scope_patterns, path_matches_target_scope,
};

use crate::domain::runtime::rag_context_policy::truncate_with_ellipsis;

const LEAD_HANDOFF_SCHEMA_VERSION: &str = "1.0";

fn truncate_preview(value: &str, max_chars: usize) -> String {
    let trimmed = value.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }

    let mut truncated = trimmed.chars().take(max_chars).collect::<String>();
    truncated.push('…');
    truncated
}

fn truncate_preview_with_suffix(value: &str, max_chars: usize, suffix: &str) -> String {
    let trimmed = value.trim();
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }

    let mut truncated = trimmed.chars().take(max_chars).collect::<String>();
    truncated.push_str(suffix);
    truncated
}

// ── Phase 46: Chief PLAN 단계 agentic context boost ──────────────────────────

/// Chief PLAN 단계에서 코드베이스를 탐색하듯 참고할 수 있는 추가 컨텍스트를 생성한다 (Phase 46).
/// git 커밋 이력, 최근 변경 통계, 과거 execution-plan.md 패턴을 수집한다.
pub(super) async fn build_agentic_plan_context(workdir: &Path, _task: &WorkTask) -> Option<String> {
    let mut sections: Vec<String> = Vec::new();

    // 1. 최근 git 커밋 이력 (PLAN 시 코드베이스 흐름 파악용)
    if let Ok(log_out) = tokio::process::Command::new("git")
        .args(["log", "--oneline", "-10"])
        .current_dir(workdir)
        .output()
        .await
    {
        if log_out.status.success() {
            let log_text = String::from_utf8_lossy(&log_out.stdout).trim().to_string();
            if !log_text.is_empty() {
                sections.push(format!("## 최근 커밋 이력 (git log)\n{}", log_text));
            }
        }
    }

    // 2. 최근 3커밋 변경 파일 통계
    if let Ok(stat_out) = tokio::process::Command::new("git")
        .args(["diff", "HEAD~3", "--stat", "--no-color"])
        .current_dir(workdir)
        .output()
        .await
    {
        if stat_out.status.success() {
            let stat_text = String::from_utf8_lossy(&stat_out.stdout).trim().to_string();
            if !stat_text.is_empty() {
                let truncated = truncate_preview_with_suffix(&stat_text, 800, "…(truncated)");
                sections.push(format!("## 최근 3커밋 변경 통계\n{}", truncated));
            }
        }
    }

    // 3. 관련 과거 execution-plan.md 탐색
    let work_base = workdir.join(".agentCompany").join("work");
    if let Ok(mut entries) = tokio::fs::read_dir(&work_base).await {
        let mut plan_files: Vec<(String, String)> = Vec::new(); // (work_id, content)
        while let Ok(Some(entry)) = entries.next_entry().await {
            if plan_files.len() >= 3 {
                break;
            }
            let plan_glob_path = entry.path().join("plan");
            if let Ok(mut plan_entries) = tokio::fs::read_dir(&plan_glob_path).await {
                while let Ok(Some(plan_entry)) = plan_entries.next_entry().await {
                    let ep_path = plan_entry.path().join("execution-plan.md");
                    if let Ok(content) = tokio::fs::read_to_string(&ep_path).await {
                        if !content.trim().is_empty() && content.len() > 50 {
                            let trimmed = truncate_preview(&content, 400);
                            plan_files
                                .push((entry.file_name().to_string_lossy().to_string(), trimmed));
                            break;
                        }
                    }
                }
            }
        }
        if !plan_files.is_empty() {
            let plans_text = plan_files
                .iter()
                .map(|(id, content)| {
                    format!(
                        "### 과거 플랜 (workId: {})\n{}",
                        &id[..id.len().min(20)],
                        content
                    )
                })
                .collect::<Vec<_>>()
                .join("\n\n");
            sections.push(format!("## 유사 과거 플랜 패턴\n{}", plans_text));
        }
    }

    if sections.is_empty() {
        return None;
    }

    Some(format!(
        "[Phase 46: Agentic PLAN Context — Chief가 코드베이스를 탐색하듯 참고하세요]\n{}",
        sections.join("\n\n")
    ))
}

pub(super) async fn read_plan_stage_context(
    workdir: &Path,
    work_id: &str,
    agent: &RuntimeUserAgent,
) -> Option<String> {
    // lead/member는 chief PLAN 산출물(execution-plan.md, reasoning-trace.md, chief-brief.md)을 필요로 한다.
    // reasoning-trace.md: chief의 추론 과정 (접근법 비교·선택 근거) → 에이전트 간 추론 공유
    // 먼저 후보 디렉토리를 우선 탐색하고, 찾지 못하면 fallback으로만 plan 하위를 순회한다.
    const CHAR_LIMIT: usize = 8_000;
    const PRIORITY_FILES: &[&str] = &["execution-plan.md", "reasoning-trace.md", "chief-brief.md"];

    let plan_parent = workdir
        .join(".agentCompany")
        .join("work")
        .join(work_id)
        .join("plan");

    let mut candidate_dirs = Vec::<PathBuf>::new();
    candidate_dirs.push(plan_parent.join(agent.id.as_str()));
    if let Some(parent_id) = agent
        .reports_to
        .as_deref()
        .filter(|value| !value.trim().is_empty())
        .filter(|value| *value != agent.id.as_str())
    {
        candidate_dirs.push(plan_parent.join(parent_id));
    }
    candidate_dirs.dedup();

    for dir in &candidate_dirs {
        if let Some(content) =
            read_plan_context_from_agent_dir(dir, PRIORITY_FILES, CHAR_LIMIT).await
        {
            return Some(content);
        }
    }

    // orchestrator 본인 실행 시에는 본인/상위 후보에서 발견되지 않으면 fallback 순회하지 않는다.
    if agent.org_level == "orchestrator" || agent.org_level == "chief" {
        return None;
    }

    let Ok(mut entries) = fs::read_dir(&plan_parent).await else {
        return None;
    };
    while let Ok(Some(entry)) = entries.next_entry().await {
        let Ok(file_type) = entry.file_type().await else {
            continue;
        };
        if !file_type.is_dir() {
            continue;
        }
        if let Some(content) =
            read_plan_context_from_agent_dir(&entry.path(), PRIORITY_FILES, CHAR_LIMIT).await
        {
            return Some(content);
        }
    }

    None
}

async fn read_plan_context_from_agent_dir(
    agent_dir: &Path,
    priority_files: &[&str],
    char_limit: usize,
) -> Option<String> {
    let mut combined = String::new();
    for file_name in priority_files {
        let candidate = agent_dir.join(file_name);
        let Ok(content) = fs::read_to_string(&candidate).await else {
            continue;
        };
        let trimmed = content.trim();
        if trimmed.is_empty() {
            continue;
        }
        if !combined.is_empty() {
            combined.push_str("\n\n---\n\n");
        }
        combined.push_str(trimmed);
    }

    if combined.is_empty() {
        return None;
    }

    Some(truncate_with_ellipsis(&combined, char_limit))
}

#[derive(Debug, Clone, Copy)]
pub(super) struct LeadArtifactValidationRule {
    file_name: &'static str,
    required_artifact_type: &'static str,
    required_headings: &'static [&'static str],
    required_table_header: &'static [&'static str],
}

#[derive(Debug, Default)]
struct ParsedMarkdownStructure {
    front_matter: HashMap<String, String>,
    headings: HashSet<String>,
    table_headers: Vec<Vec<String>>,
}

fn normalize_markdown_token(raw: &str) -> String {
    raw.trim()
        .trim_matches('`')
        .trim_matches('*')
        .trim_matches('_')
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn parse_markdown_heading(line: &str) -> Option<String> {
    let trimmed = line.trim_start();
    if !trimmed.starts_with('#') {
        return None;
    }
    let heading = trimmed.trim_start_matches('#').trim();
    if heading.is_empty() {
        return None;
    }
    Some(normalize_markdown_token(heading))
}

fn parse_markdown_table_cells(line: &str) -> Vec<String> {
    line.trim()
        .trim_matches('|')
        .split('|')
        .map(normalize_markdown_token)
        .filter(|value| !value.is_empty())
        .collect::<Vec<_>>()
}

fn is_markdown_table_divider(line: &str) -> bool {
    let trimmed = line.trim();
    if !trimmed.contains('|') {
        return false;
    }
    trimmed.trim_matches('|').split('|').all(|segment| {
        let normalized = segment.trim();
        !normalized.is_empty() && normalized.chars().all(|ch| matches!(ch, '-' | ':' | ' '))
    })
}

fn parse_markdown_front_matter(content: &str) -> HashMap<String, String> {
    let mut lines = content.lines();
    let Some(first_line) = lines.next() else {
        return HashMap::new();
    };
    if first_line.trim() != "---" {
        return HashMap::new();
    }

    let mut front_matter = HashMap::<String, String>::new();
    for line in lines {
        let trimmed = line.trim();
        if trimmed == "---" {
            break;
        }
        if trimmed.is_empty() {
            continue;
        }
        let Some((key, value)) = trimmed.split_once(':') else {
            continue;
        };
        front_matter.insert(
            normalize_markdown_token(key),
            value
                .trim()
                .trim_matches('"')
                .trim_matches('\'')
                .to_string(),
        );
    }
    front_matter
}

fn parse_markdown_structure(content: &str) -> ParsedMarkdownStructure {
    let lines = content.lines().collect::<Vec<_>>();
    let front_matter = parse_markdown_front_matter(content);
    let mut headings = HashSet::<String>::new();
    let mut table_headers = Vec::<Vec<String>>::new();

    let mut index = 0usize;
    while index < lines.len() {
        let line = lines[index].trim_end();
        if let Some(heading) = parse_markdown_heading(line) {
            headings.insert(heading);
            index += 1;
            continue;
        }

        if line.contains('|')
            && index + 1 < lines.len()
            && is_markdown_table_divider(lines[index + 1])
        {
            let headers = parse_markdown_table_cells(line);
            if !headers.is_empty() {
                table_headers.push(headers);
            }
            index += 2;
            continue;
        }

        index += 1;
    }

    ParsedMarkdownStructure {
        front_matter,
        headings,
        table_headers,
    }
}

pub(super) async fn validate_lead_work_handoff_artifacts(
    output_dir: &Path,
) -> Result<(), Vec<String>> {
    const RULES: &[LeadArtifactValidationRule] = &[
        LeadArtifactValidationRule {
            file_name: "work-breakdown.md",
            required_artifact_type: "work-breakdown",
            required_headings: &["work breakdown", "scope matrix", "file lock strategy"],
            required_table_header: &["role", "target files", "task", "dod"],
        },
        LeadArtifactValidationRule {
            file_name: "member-handoff.md",
            required_artifact_type: "member-handoff",
            required_headings: &["member handoff", "delegation matrix", "escalation rules"],
            required_table_header: &[
                "to(role)",
                "input files",
                "change instructions",
                "verification",
            ],
        },
        LeadArtifactValidationRule {
            file_name: "verification-plan.md",
            required_artifact_type: "verification-plan",
            required_headings: &["verification plan", "command matrix", "failure handling"],
            required_table_header: &["command", "scope", "expected signal", "owner"],
        },
    ];

    let mut issues = Vec::<String>::new();
    for rule in RULES {
        let artifact_path = output_dir.join(rule.file_name);
        let Ok(content) = fs::read_to_string(&artifact_path).await else {
            issues.push(format!("{} 파일이 없습니다.", rule.file_name));
            continue;
        };
        let parsed = parse_markdown_structure(&content);
        let schema_version = parsed
            .front_matter
            .get("schemaversion")
            .map(|value| value.trim())
            .unwrap_or("");
        if schema_version != LEAD_HANDOFF_SCHEMA_VERSION {
            issues.push(format!(
                "{} front-matter schemaVersion 누락/불일치: expected `{}`",
                rule.file_name, LEAD_HANDOFF_SCHEMA_VERSION
            ));
        }
        let artifact_type = parsed
            .front_matter
            .get("artifacttype")
            .map(|value| value.trim().to_lowercase())
            .unwrap_or_default();
        if artifact_type != rule.required_artifact_type {
            issues.push(format!(
                "{} front-matter artifactType 누락/불일치: expected `{}`",
                rule.file_name, rule.required_artifact_type
            ));
        }
        for heading in rule.required_headings {
            let expected = normalize_markdown_token(heading);
            if !parsed.headings.contains(expected.as_str()) {
                issues.push(format!(
                    "{} 필수 heading 누락: `{}`",
                    rule.file_name, heading
                ));
            }
        }
        let required_header = rule
            .required_table_header
            .iter()
            .map(|value| normalize_markdown_token(value))
            .collect::<Vec<_>>();
        let table_header_exists = parsed
            .table_headers
            .iter()
            .any(|header| header.as_slice() == required_header.as_slice());
        if !table_header_exists {
            issues.push(format!(
                "{} 필수 표 헤더 누락: {}",
                rule.file_name,
                rule.required_table_header.join(" | ")
            ));
        }
    }

    if issues.is_empty() {
        Ok(())
    } else {
        Err(issues)
    }
}

async fn read_git_tracked_files(workdir: &Path) -> Vec<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(workdir)
        .args(["ls-files", "--cached"])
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
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(normalize_path_value)
        .collect()
}

pub(super) fn extract_task_keywords(task: &WorkTask) -> Vec<String> {
    let mut seen = HashSet::<String>::new();
    let source = format!(
        "{} {} {} {}",
        task.title,
        task.goal.clone().unwrap_or_default(),
        task.dod.join(" "),
        task.target_files.join(" ")
    );

    let mut keywords = Vec::<String>::new();
    for token in source.split(|ch: char| !ch.is_alphanumeric() && ch != '_' && ch != '-') {
        let lowered = token.trim().to_lowercase();
        if lowered.len() < 3 {
            continue;
        }
        if matches!(
            lowered.as_str(),
            "the"
                | "and"
                | "for"
                | "with"
                | "this"
                | "that"
                | "from"
                | "file"
                | "files"
                | "test"
                | "tests"
                | "수정"
                | "구현"
                | "검증"
                | "작업"
                | "파일"
        ) {
            continue;
        }
        if seen.insert(lowered.clone()) {
            keywords.push(lowered);
        }
        if keywords.len() >= 18 {
            break;
        }
    }
    keywords
}

fn line_contains_keywords(line: &str, keywords: &[String]) -> usize {
    if keywords.is_empty() {
        return 0;
    }
    let lowered = line.to_lowercase();
    keywords
        .iter()
        .filter(|keyword| lowered.contains(keyword.as_str()))
        .count()
}

fn detect_symbol_signature(line: &str, ext: &str) -> Option<String> {
    let trimmed = line.trim_start();
    let is_match = match ext {
        "rs" => {
            trimmed.starts_with("fn ")
                || trimmed.starts_with("pub fn ")
                || trimmed.starts_with("async fn ")
                || trimmed.starts_with("pub async fn ")
                || trimmed.starts_with("struct ")
                || trimmed.starts_with("pub struct ")
                || trimmed.starts_with("enum ")
                || trimmed.starts_with("pub enum ")
                || trimmed.starts_with("trait ")
                || trimmed.starts_with("pub trait ")
                || trimmed.starts_with("impl ")
        }
        "ts" | "tsx" | "js" | "jsx" => {
            trimmed.starts_with("function ")
                || trimmed.starts_with("export function ")
                || trimmed.starts_with("const ")
                || trimmed.starts_with("export const ")
                || trimmed.starts_with("class ")
                || trimmed.starts_with("export class ")
                || trimmed.starts_with("interface ")
                || trimmed.starts_with("export interface ")
                || trimmed.starts_with("type ")
                || trimmed.starts_with("export type ")
        }
        "py" => trimmed.starts_with("def ") || trimmed.starts_with("class "),
        _ => false,
    };
    if !is_match {
        return None;
    }

    Some(truncate_with_ellipsis(trimmed, 120))
}

fn render_line_window(
    relative_path: &str,
    label: &str,
    lines: &[&str],
    start: usize,
    end: usize,
) -> String {
    let safe_start = start.min(lines.len());
    let safe_end = end.min(lines.len()).max(safe_start);
    let snippet = lines[safe_start..safe_end]
        .iter()
        .enumerate()
        .map(|(offset, line)| {
            format!(
                "{:>4}: {}",
                safe_start + offset + 1,
                truncate_with_ellipsis(line, 180)
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    format!("### {} :: {}\n{}", relative_path, label, snippet)
}

fn extract_symbol_or_keyword_blocks(
    relative_path: &str,
    content: &str,
    keywords: &[String],
    max_blocks: usize,
    max_lines_per_block: usize,
    max_chars: usize,
) -> Vec<String> {
    if max_blocks == 0 || max_lines_per_block == 0 || max_chars == 0 {
        return Vec::new();
    }

    let lines = content.lines().collect::<Vec<_>>();
    if lines.is_empty() {
        return Vec::new();
    }

    let extension = relative_path
        .rsplit('.')
        .next()
        .map(|value| value.to_lowercase())
        .unwrap_or_default();
    let mut symbol_starts = Vec::<(usize, String)>::new();
    for (index, line) in lines.iter().enumerate() {
        if let Some(signature) = detect_symbol_signature(line, extension.as_str()) {
            symbol_starts.push((index, signature));
        }
    }

    let mut blocks = Vec::<String>::new();

    if !symbol_starts.is_empty() {
        let mut scored = Vec::<(usize, usize, usize, String)>::new();
        for (idx, (start, signature)) in symbol_starts.iter().enumerate() {
            let next_start = symbol_starts
                .get(idx + 1)
                .map(|item| item.0)
                .unwrap_or(lines.len());
            let end = (start + max_lines_per_block)
                .min(next_start)
                .min(lines.len());
            let mut score = line_contains_keywords(signature, keywords);
            for line in &lines[*start..(*start + 8).min(end)] {
                score += line_contains_keywords(line, keywords);
            }
            scored.push((*start, end, score, signature.clone()));
        }
        scored.sort_by(|left, right| right.2.cmp(&left.2).then(left.0.cmp(&right.0)));

        let picked = if scored.iter().any(|item| item.2 > 0) {
            scored
                .into_iter()
                .filter(|item| item.2 > 0)
                .take(max_blocks)
                .collect::<Vec<_>>()
        } else {
            scored.into_iter().take(max_blocks).collect::<Vec<_>>()
        };

        for (start, end, _score, signature) in picked {
            blocks.push(render_line_window(
                relative_path,
                &signature,
                &lines,
                start,
                end,
            ));
        }
    } else {
        let keyword_line = lines
            .iter()
            .enumerate()
            .find(|(_, line)| line_contains_keywords(line, keywords) > 0)
            .map(|(index, _)| index)
            .unwrap_or(0);
        let start = keyword_line.saturating_sub(8);
        let end = (start + max_lines_per_block).min(lines.len());
        blocks.push(render_line_window(
            relative_path,
            "context excerpt",
            &lines,
            start,
            end,
        ));
    }

    let mut output = Vec::<String>::new();
    let mut current_chars = 0usize;
    for block in blocks {
        let next_chars = current_chars + block.len();
        if !output.is_empty() && next_chars > max_chars {
            break;
        }
        current_chars = next_chars;
        output.push(block);
    }
    output
}

pub(super) async fn build_repo_code_context_excerpt(
    workdir: &Path,
    task: &WorkTask,
    max_files: usize,
    max_chars: usize,
) -> Option<String> {
    let patterns = normalize_target_scope_patterns(&task.target_files);
    if patterns.is_empty() || max_files == 0 || max_chars == 0 {
        return None;
    }

    let tracked = read_git_tracked_files(workdir).await;
    if tracked.is_empty() {
        return None;
    }

    let mut selected_paths = tracked
        .into_iter()
        .filter(|path| {
            patterns
                .iter()
                .any(|pattern| path_matches_target_scope(path, pattern))
        })
        .take(max_files)
        .collect::<Vec<_>>();
    selected_paths.sort();
    selected_paths.dedup();
    if selected_paths.is_empty() {
        return None;
    }

    let keywords = extract_task_keywords(task);
    let per_file_char_budget = (max_chars / selected_paths.len().max(1)).max(800);
    let mut blocks = Vec::<String>::new();
    for relative_path in selected_paths {
        let full_path = workdir.join(&relative_path);
        let Ok(content) = fs::read_to_string(&full_path).await else {
            continue;
        };
        let trimmed = content.trim();
        if trimmed.is_empty() {
            continue;
        }
        let excerpts = extract_symbol_or_keyword_blocks(
            &relative_path,
            trimmed,
            &keywords,
            2,
            36,
            per_file_char_budget,
        );
        if excerpts.is_empty() {
            continue;
        }
        blocks.extend(excerpts);
    }

    if blocks.is_empty() {
        return None;
    }

    Some(truncate_with_ellipsis(&blocks.join("\n\n"), max_chars))
}

// ── Phase 48: WORK 단계 parsed-plan.json 보강 헬퍼 ──────────────────────────
/// PLAN 단계에서 저장한 parsed-plan.json을 읽어 WORK 프롬프트 보강용 문자열을 반환한다.
/// {workdir}/.agentCompany/work/{work_id}/plan/*/parsed-plan.json 에서 검색한다.
pub(super) async fn load_parsed_plan_supplement(workdir: &Path, work_id: &str) -> Option<String> {
    let plan_dir = workdir
        .join(".agentCompany")
        .join("work")
        .join(work_id)
        .join("plan");

    let mut entries = tokio::fs::read_dir(&plan_dir).await.ok()?;
    while let Ok(Some(entry)) = entries.next_entry().await {
        let parsed_path = entry.path().join("parsed-plan.json");
        if let Ok(content) = tokio::fs::read_to_string(&parsed_path).await {
            if let Ok(parsed) = serde_json::from_str::<ParsedPlan>(&content) {
                let mut parts: Vec<String> = vec![
                    "[PLAN 단계 구조화 계획 — 정밀 파일 범위 및 검증 명령 (Phase 48)]".to_string(),
                ];
                if !parsed.target_files.is_empty() {
                    parts.push(format!("target_files: {}", parsed.target_files.join(", ")));
                }
                if !parsed.verification.is_empty() {
                    parts.push(format!("verification: {}", parsed.verification.join("; ")));
                }
                if !parsed.workstreams.is_empty() {
                    let ws_str: Vec<String> = parsed
                        .workstreams
                        .iter()
                        .map(|ws| {
                            format!(
                                "{} → owner={} files={}",
                                ws.id,
                                ws.owner,
                                ws.files.join(",")
                            )
                        })
                        .collect();
                    parts.push(format!("workstreams: {}", ws_str.join("; ")));
                }
                return Some(parts.join("\n"));
            }
        }
    }
    None
}

// ── Phase 49: chief-brief.md 자동 생성 헬퍼 ─────────────────────────────────
/// ParsedPlan에서 human-readable chief-brief.md 내용을 생성한다.
pub(super) fn generate_chief_brief_from_parsed(plan: &ParsedPlan, task_title: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    lines.push(format!("# Chief Brief: {}", task_title));
    lines.push(String::new());
    if !plan.target_files.is_empty() {
        lines.push("## 목표 파일 범위".to_string());
        for f in &plan.target_files {
            lines.push(format!("- `{}`", f));
        }
    }
    if !plan.verification.is_empty() {
        lines.push(String::new());
        lines.push("## 검증 명령".to_string());
        for v in &plan.verification {
            lines.push(format!("- `{}`", v));
        }
    }
    if !plan.workstreams.is_empty() {
        lines.push(String::new());
        lines.push("## Workstream 분배".to_string());
        lines.push("| ID | Owner | 파일 범위 |".to_string());
        lines.push("|---|---|---|".to_string());
        for ws in &plan.workstreams {
            lines.push(format!(
                "| {} | {} | {} |",
                ws.id,
                ws.owner,
                ws.files.join(", ")
            ));
        }
    }
    lines.push(String::new());
    lines.push("_자동 생성: Chief PLAN 산출물에서 추출 (Phase 49)_".to_string());
    lines.join("\n")
}

// ── Phase 53 + R6: lead/member용 chief-brief.md + debate-summary.md 로더 ──────
/// PLAN 단계에서 chief가 생성한 chief-brief.md를 읽어 반환한다 (Phase 53).
/// R6: debate-summary.md도 검색하여 합산한다.
/// {workdir}/.agentCompany/work/{work_id}/plan/*/chief-brief.md 를 검색한다.
pub(super) async fn load_chief_brief_for_subordinate(
    workdir: &Path,
    work_id: &str,
) -> Option<String> {
    let plan_dir = workdir
        .join(".agentCompany")
        .join("work")
        .join(work_id)
        .join("plan");

    let mut result_parts: Vec<String> = Vec::new();

    // 1) chief-brief.md (기존)
    if let Ok(mut entries) = tokio::fs::read_dir(&plan_dir).await {
        while let Ok(Some(entry)) = entries.next_entry().await {
            let brief_path = entry.path().join("chief-brief.md");
            if let Ok(content) = tokio::fs::read_to_string(&brief_path).await {
                if !content.trim().is_empty() {
                    result_parts.push(format!(
                        "[Chief Brief — lead/member 참조용 (Phase 53)]\n{}",
                        content.trim()
                    ));
                    break;
                }
            }
        }
    }

    // 2) debate-summary.md (R6 신규)
    let debate_path = workdir
        .join(".agentCompany")
        .join("work")
        .join(work_id)
        .join("debate-summary.md");
    if let Ok(debate) = tokio::fs::read_to_string(&debate_path).await {
        if !debate.trim().is_empty() {
            result_parts.push(format!(
                "[Cross-Agent Debate Summary — 합의된 접근법 (Phase R6)]\n{}",
                debate.trim()
            ));
        }
    }

    if result_parts.is_empty() {
        None
    } else {
        Some(result_parts.join("\n\n---\n\n"))
    }
}

// ── Phase R5: 불확실성 경고 로더 ─────────────────────────────────────────────
/// plan-confidence.json에서 불확실성 영역을 읽어 WORK 프롬프트용 경고 블록을 생성한다.
pub(super) async fn load_uncertainty_warning(workdir: &Path, work_id: &str) -> Option<String> {
    let conf_path = workdir
        .join(".agentCompany")
        .join("work")
        .join(work_id)
        .join("plan-confidence.json");

    let raw = tokio::fs::read_to_string(&conf_path).await.ok()?;
    let val: serde_json::Value = serde_json::from_str(&raw).ok()?;

    let confidence_score = val
        .get("confidenceScore")
        .and_then(|v| v.as_u64())
        .unwrap_or(50) as u32;
    let uncertainty_areas: Vec<String> = val
        .get("uncertaintyAreas")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    let calibrated_conf = val.get("calibratedConfidence").and_then(|v| v.as_u64());
    let calibration_factor = if let Some(cal) = calibrated_conf {
        if confidence_score > 0 {
            cal as f64 / confidence_score as f64
        } else {
            1.0
        }
    } else {
        1.0
    };

    let block = super::reasoning_engine::build_uncertainty_warning_block(
        confidence_score,
        &uncertainty_areas,
        calibration_factor,
    );
    if block.is_empty() { None } else { Some(block) }
}

// ── Layer 4: 프롬프트 진화 genome modifiers 로드 ─────────────────────────────

/// 프롬프트 진화 시스템에서 현재 work_id에 할당된 genome의 modifier를 로드한다.
/// genome-assignments.json에서 work_id 매핑 확인 → population.json에서 genes 조회 → modifiers 텍스트 반환.
pub(super) async fn load_evo_modifiers(workdir: &std::path::Path, work_id: &str) -> Option<String> {
    let evo_dir = workdir
        .join(".agentCompany")
        .join("learning-data")
        .join("prompt-evo");

    // 1. assignments에서 genome_id 조회
    let assignments_path = evo_dir.join("genome-assignments.json");
    let raw = tokio::fs::read_to_string(&assignments_path).await.ok()?;
    let assignments: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let genome_id = assignments.get(work_id)?.as_str()?;

    // 2. population.json에서 해당 genome의 modifiers 조회
    let pop_path = evo_dir.join("population.json");
    let pop_raw = tokio::fs::read_to_string(&pop_path).await.ok()?;
    let pop: serde_json::Value = serde_json::from_str(&pop_raw).ok()?;
    let genomes = pop.get("genomes")?.as_array()?;

    let genome = genomes
        .iter()
        .find(|g| g.get("genome_id").and_then(|v| v.as_str()) == Some(genome_id))?;

    let genes = genome.get("genes")?.as_object()?;

    // 3. genes → modifier 텍스트 변환 (간소화된 Rust 측 변환)
    let mut lines: Vec<String> = Vec::new();

    if let Some(val) = genes.get("role_framing").and_then(|v| v.as_str()) {
        match val {
            "strict_hierarchy" => {
                lines.push("- 반드시 chief → lead → member 위계를 엄격히 지키세요.".to_string())
            }
            "autonomous" => lines.push("- 자율적으로 판단하여 실행하세요.".to_string()),
            _ => {} // collaborative = default, no modifier
        }
    }
    if let Some(val) = genes.get("constraint_emphasis").and_then(|v| v.as_str()) {
        match val {
            "minimal" => lines.push("- 규칙보다 결과를 우선하세요.".to_string()),
            "strict" => lines.push(
                "- 모든 제약 조건을 엄격히 준수하세요. Non-Goals를 절대 건드리지 마세요."
                    .to_string(),
            ),
            _ => {}
        }
    }
    if let Some(val) = genes.get("plan_detail_level").and_then(|v| v.as_str()) {
        match val {
            "concise" => lines.push("- PLAN은 핵심 변경사항만 간결하게 작성하세요.".to_string()),
            "verbose" => lines.push("- PLAN을 최대한 상세하게 작성하세요. 변경 위치, 이유, 예상 부작용, 검증 방법을 모두 포함.".to_string()),
            _ => {}
        }
    }
    if let Some(val) = genes.get("verification_emphasis").and_then(|v| v.as_str()) {
        match val {
            "light" => lines.push("- 빌드 통과 여부만 빠르게 확인하세요.".to_string()),
            "thorough" => lines.push("- 검증을 철저히 수행하세요. 빌드, 테스트, 타입 체크, 린트를 모두 실행하고 결과를 기록하세요.".to_string()),
            _ => {}
        }
    }
    if let Some(val) = genes.get("exploration_depth").and_then(|v| v.as_str()) {
        match val {
            "minimal" => lines
                .push("- 파일 탐색을 최소화하세요. 이미 알고 있는 파일만 수정하세요.".to_string()),
            "deep" => lines.push(
                "- 파일 탐색을 깊이 수행하세요. 관련 파일 5개 이상을 읽은 뒤 계획을 세우세요."
                    .to_string(),
            ),
            _ => {}
        }
    }
    if let Some(val) = genes
        .get("failure_avoidance_weight")
        .and_then(|v| v.as_str())
    {
        if val == "high" {
            lines.push("- [경고] 과거 실패 패턴을 최우선으로 회피하세요.".to_string());
        }
    }
    if let Some(val) = genes.get("dod_strictness").and_then(|v| v.as_str()) {
        match val {
            "flexible" => {
                lines.push("- DoD는 가이드라인으로 참고하되 유연하게 적용하세요.".to_string())
            }
            "strict" => lines.push("- DoD의 모든 항목을 빠짐없이 달성하세요.".to_string()),
            _ => {}
        }
    }
    if let Some(val) = genes.get("reporting_verbosity").and_then(|v| v.as_str()) {
        match val {
            "brief" => lines.push("- 보고서는 핵심만 간결하게 작성하세요.".to_string()),
            "detailed" => lines.push(
                "- 보고서를 상세히 작성하세요. 변경 이유, 접근법 비교, 검증 결과를 포함."
                    .to_string(),
            ),
            _ => {}
        }
    }

    if lines.is_empty() {
        None
    } else {
        Some(lines.join("\n"))
    }
}

#[cfg(test)]
mod tests {
    use super::{truncate_preview, truncate_preview_with_suffix};

    #[test]
    fn truncate_preview_preserves_utf8_boundaries() {
        let input = "해".repeat(500);

        let truncated = truncate_preview(&input, 400);

        assert!(truncated.ends_with('…'));
        assert_eq!(truncated.chars().count(), 401);
        assert!(truncated.starts_with(&"해".repeat(400)));
    }

    #[test]
    fn truncate_preview_with_suffix_preserves_utf8_boundaries() {
        let input = "해".repeat(900);

        let truncated = truncate_preview_with_suffix(&input, 800, "…(truncated)");

        assert!(truncated.ends_with("…(truncated)"));
        assert_eq!(truncated.chars().count(), 812);
        assert!(truncated.starts_with(&"해".repeat(800)));
    }
}
