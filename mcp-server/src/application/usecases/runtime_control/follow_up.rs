use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

use tokio::fs;

use crate::domain::runtime::{entities::WorkTask, rag_context_policy::truncate_with_ellipsis};

const FOLLOW_UP_DIRECTIVE_MARKER_PREFIX: &str = "[FOLLOW-UP:";
const FOLLOW_UP_REQUEST_PREFIX: &str = "후속 작업 진행 요청:";
const FOLLOW_UP_REQUEST_PREFIX_BASE: &str = "후속 작업 진행 요청";

const FOLLOW_UP_SECTION_HEADERS: [&str; 19] = [
    "후속",
    "follow-up",
    "follow up",
    "후속 액션",
    "후속 작업",
    "next step",
    "next steps",
    "추가 작업",
    "다음 사이클",
    "backlog",
    "todo",
    "to-do",
    "남은 리스크",
    "잔여 리스크",
    "미해결 리스크",
    "remaining risk",
    "remaining risks",
    "residual risk",
    "residual risks",
];

const FOLLOW_UP_KEYWORDS: [&str; 15] = [
    "후속",
    "follow-up",
    "follow up",
    "추가 작업",
    "next cycle",
    "next directive",
    "다음 사이클",
    "백로그",
    "todo",
    "to-do",
    "남은 리스크",
    "잔여 리스크",
    "remaining risk",
    "residual risk",
    "open risk",
];

#[derive(Debug, Clone)]
pub(super) struct CompoundFollowUpSuggestion {
    pub(super) summary: String,
    pub(super) directive_draft: String,
}

pub(super) fn follow_up_directive_marker(work_id: &str) -> String {
    format!("{FOLLOW_UP_DIRECTIVE_MARKER_PREFIX}{work_id}]")
}

fn mentions_runtime_control_split_backlog(text: &str) -> bool {
    let normalized = text.to_lowercase();
    mentions_runtime_control_split_backlog_normalized(&normalized)
}

fn mentions_runtime_control_split_backlog_normalized(normalized: &str) -> bool {
    let mentions_runtime_control = normalized.contains("runtime_control.rs")
        || normalized.contains("runtime-control.rs")
        || normalized.contains("runtime control.rs");
    let mentions_split = normalized.contains("분할") || normalized.contains("split");
    let mentions_backlog = normalized.contains("백로그") || normalized.contains("backlog");

    mentions_runtime_control && mentions_split && mentions_backlog
}

pub(super) fn task_requires_runtime_control_split_backlog_gate(task: &WorkTask) -> bool {
    let mut haystack = String::with_capacity(task.title.len() + task.dod.len() * 32);
    haystack.push_str(&task.title);
    if !task.dod.is_empty() {
        haystack.push(' ');
        haystack.push_str(&task.dod.join(" "));
    }
    mentions_runtime_control_split_backlog(&haystack)
}

async fn read_latest_compound_history_content(workdir: &Path, work_id: &str) -> Option<String> {
    let solutions_dir = workdir
        .join(".agentCompany")
        .join("knowledge-base")
        .join("history")
        .join("solutions");
    if !solutions_dir.exists() {
        return None;
    }

    let suffix = format!("-{}-compound.md", work_id);
    let mut matches: Vec<(String, PathBuf)> = Vec::new();
    let mut entries = fs::read_dir(&solutions_dir).await.ok()?;
    while let Ok(Some(entry)) = entries.next_entry().await {
        let file_name = entry.file_name().to_string_lossy().to_string();
        if file_name.ends_with(&suffix) {
            matches.push((file_name, entry.path()));
        }
    }

    matches.sort_by(|a, b| a.0.cmp(&b.0));
    let (_, latest_path) = matches.last()?.clone();
    let content = fs::read_to_string(latest_path).await.ok()?;
    if content.trim().is_empty() {
        return None;
    }

    Some(content)
}

pub(super) fn normalize_follow_up_candidate(raw_line: &str) -> Option<String> {
    let mut line = raw_line.trim();
    if line.is_empty() || line.starts_with("```") || line.starts_with('#') {
        return None;
    }

    for prefix in ["- ", "* ", "+ "] {
        if let Some(rest) = line.strip_prefix(prefix) {
            line = rest.trim_start();
            break;
        }
    }

    if let Some((head, rest)) = line.split_once(". ")
        && head.chars().all(|ch| ch.is_ascii_digit())
    {
        line = rest.trim_start();
    } else if let Some((head, rest)) = line.split_once(") ")
        && head.chars().all(|ch| ch.is_ascii_digit())
    {
        line = rest.trim_start();
    }

    let candidate = line.trim_matches('`').trim();
    if candidate.is_empty() {
        return None;
    }

    Some(candidate.to_string())
}

pub(super) fn markdown_header_text(raw_line: &str) -> Option<String> {
    let line = raw_line.trim();
    if !line.starts_with('#') {
        return None;
    }

    let header = line.trim_start_matches('#').trim().to_lowercase();
    if header.is_empty() {
        return None;
    }

    Some(header)
}

pub(super) fn is_follow_up_section_header(header: &str) -> bool {
    FOLLOW_UP_SECTION_HEADERS
        .iter()
        .any(|keyword| header.contains(keyword))
}

pub(super) fn extract_follow_up_candidates(content: &str) -> Vec<String> {
    let mut seen = HashSet::<String>::new();
    let mut picks = Vec::<String>::new();
    let mut in_follow_up_section = false;

    for raw_line in content.lines() {
        if let Some(header) = markdown_header_text(raw_line) {
            in_follow_up_section = is_follow_up_section_header(&header);
            continue;
        }

        let Some(candidate) = normalize_follow_up_candidate(raw_line) else {
            continue;
        };
        if is_non_actionable_follow_up_candidate(&candidate) {
            continue;
        }
        let lowered = candidate.to_lowercase();
        let matches_keyword = FOLLOW_UP_KEYWORDS
            .iter()
            .any(|keyword| lowered.contains(keyword));
        if !in_follow_up_section && !matches_keyword {
            continue;
        }
        if lowered.contains("제안해줘") {
            continue;
        }
        if !seen.insert(lowered) {
            continue;
        }
        picks.push(truncate_with_ellipsis(&candidate, 180));
        if picks.len() >= 4 {
            break;
        }
    }

    picks
}

fn is_non_actionable_follow_up_candidate(candidate: &str) -> bool {
    let compact = candidate
        .trim()
        .to_lowercase()
        .chars()
        .filter(|ch| {
            !ch.is_whitespace()
                && !matches!(
                    ch,
                    '`' | '.'
                        | ','
                        | ':'
                        | ';'
                        | '!'
                        | '?'
                        | '-'
                        | '_'
                        | '('
                        | ')'
                        | '['
                        | ']'
                        | '"'
                        | '\''
                        | '/'
                )
        })
        .collect::<String>();

    matches!(
        compact.as_str(),
        "없음"
            | "없습니다"
            | "없다"
            | "해당없음"
            | "추가없음"
            | "후속없음"
            | "후속작업없음"
            | "후속액션없음"
            | "리스크없음"
            | "none"
            | "na"
            | "nofollowup"
            | "noneidentified"
            | "noremainingrisk"
            | "noactionrequired"
    )
}

fn normalize_follow_up_seed_title(title: &str) -> String {
    let mut normalized = title
        .replace('\n', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .to_string();

    while let Some(rest) = strip_follow_up_request_prefix(&normalized) {
        normalized = rest.to_string();
    }

    strip_related_work_suffix(&normalized)
}

fn strip_follow_up_request_prefix(value: &str) -> Option<&str> {
    let trimmed = value.trim_start();
    let rest = trimmed.strip_prefix(FOLLOW_UP_REQUEST_PREFIX_BASE)?;
    let rest = rest.trim_start();
    let rest = rest.strip_prefix(':').or_else(|| rest.strip_prefix('：'))?;

    Some(rest.trim_start())
}

fn strip_related_work_suffix(value: &str) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    let lowered = trimmed.to_lowercase();
    if let Some(index) = lowered.rfind(" (related:") {
        let candidate = trimmed[..index].trim();
        if !candidate.is_empty() {
            return candidate.to_string();
        }
    }

    trimmed.to_string()
}

fn build_follow_up_directive_draft(work_id: &str, title: &str, items: &[String]) -> String {
    let marker = follow_up_directive_marker(work_id);
    let clean_title = normalize_follow_up_seed_title(title);
    let display_title = if clean_title.is_empty() {
        "이전 작업 후속 진행".to_string()
    } else {
        clean_title
    };
    let mut lines = vec![
        format!("후속 작업 진행 요청: {display_title}"),
        format!("- relatedWorkId: {work_id}"),
        format!("- relatedTitle: {display_title}"),
        format!("- internalMarker: {marker}"),
        "- 목적: compound 단계에서 식별한 후속 항목을 backlog로 분해하고 PLAN을 시작한다."
            .to_string(),
    ];

    if items.is_empty() {
        lines.push("- 후속 항목: compound 기록을 검토해 1개 이상 정의해 주세요.".to_string());
    } else {
        for item in items {
            lines.push(format!("- 후속 항목: {item}"));
        }
    }

    lines.push(
        "- 요청: chief가 DoD/승인 게이트를 확정하고 lead/member 실행 계획으로 위임해 주세요."
            .to_string(),
    );
    lines.push(
        "scope: src/ 하위 관련 파일(예: apps/web/src/**, apps/api/src/**, web/src/**, mcp-server/src/**)을 수정/구현하고 테스트를 추가한다."
            .to_string(),
    );
    lines.push(format!(
        "goal: {} 관련 후속 기능 개발을 완료하고 검증까지 통과한다.",
        display_title
    ));
    lines.push(
        "targetFiles: apps/web/src/**, apps/api/src/**, web/src/**, mcp-server/src/**".to_string(),
    );
    lines.push(
        "verificationCommands: cargo test --quiet -p mcp-server, npm -C web run -s typecheck"
            .to_string(),
    );
    lines.push(
        "nonGoals: 정책 문구/문서만 반복 수정하지 않는다. 최소 1개 이상의 소스 코드 수정과 테스트를 포함한다."
            .to_string(),
    );

    lines.join("\n")
}

pub(super) async fn build_compound_follow_up_suggestion(
    workdir: &Path,
    work_id: &str,
    title: &str,
) -> Option<CompoundFollowUpSuggestion> {
    let history = read_latest_compound_history_content(workdir, work_id).await?;
    let items = extract_follow_up_candidates(&history);
    if items.is_empty() {
        return None;
    }

    Some(CompoundFollowUpSuggestion {
        summary: truncate_with_ellipsis(&items.join(" | "), 260),
        directive_draft: build_follow_up_directive_draft(work_id, title, &items),
    })
}

pub(super) fn is_runtime_control_split_backlog_follow_up_instruction(
    instruction: &str,
    normalized_work_id: &str,
    normalized_marker: &str,
) -> bool {
    let normalized_instruction = instruction.to_lowercase();
    if normalized_instruction.contains(normalized_marker) {
        return true;
    }

    normalized_instruction.contains(normalized_work_id)
        && mentions_runtime_control_split_backlog_normalized(&normalized_instruction)
}

#[cfg(test)]
mod tests {
    use super::{
        build_follow_up_directive_draft, extract_follow_up_candidates, is_follow_up_section_header,
        is_runtime_control_split_backlog_follow_up_instruction, markdown_header_text,
        normalize_follow_up_candidate, normalize_follow_up_seed_title,
        task_requires_runtime_control_split_backlog_gate,
    };
    use crate::domain::runtime::entities::WorkTask;

    fn sample_task(title: &str, dod: &[&str]) -> WorkTask {
        WorkTask {
            work_id: "work-123".to_string(),
            title: title.to_string(),
            dod: dod.iter().map(|item| item.to_string()).collect(),
            goal: None,
            target_files: Vec::new(),
            verification_commands: Vec::new(),
            non_goals: Vec::new(),
            work_execution_mode: None,
            assignee: "strategy-chief".to_string(),
            status: "pending".to_string(),
            directive_id: Some("directive-123".to_string()),
            risk_level: Some("high".to_string()),
            due_by: Some("2026-02-24T00:00:00Z".to_string()),
            execution_mode: None,
        }
    }

    #[test]
    fn follow_up_candidates_include_remaining_risk_section_items() {
        let content = r#"
## 완료 상태
- CEO 대시보드 반영 완료

## 남은 리스크
- runtime_control.rs 승인 게이트 조건 문구를 운영 가이드에 동기화
- 승인 이벤트 누락 감지 경보를 추가

## 참고
- 단순 메모
"#;

        let picks = extract_follow_up_candidates(content);
        assert_eq!(picks.len(), 2);
        assert!(picks[0].contains("runtime_control.rs"));
        assert!(picks[1].contains("승인 이벤트"));
    }

    #[test]
    fn follow_up_candidates_exclude_prompt_request_line() {
        let content = r#"
- 승인 시 COMPOUND에 남길 표준 자산 항목을 제안해줘.
- 후속 액션: runtime_control.rs 분할 백로그를 directive로 등록
"#;

        let picks = extract_follow_up_candidates(content);
        assert_eq!(picks.len(), 1);
        assert!(picks[0].contains("후속 액션"));
    }

    #[test]
    fn follow_up_candidates_ignore_non_actionable_placeholders() {
        let content = r#"
## 남은 리스크
- 없음
- N/A
- no follow-up
- 후속 액션 없음
"#;

        let picks = extract_follow_up_candidates(content);
        assert!(picks.is_empty());
    }

    #[test]
    fn follow_up_candidates_include_remaining_risks_header_in_english() {
        let content = r#"
## Remaining Risks
- 승인 이벤트 누락 감지 경보를 추가
"#;

        let picks = extract_follow_up_candidates(content);
        assert_eq!(picks.len(), 1);
        assert!(picks[0].contains("승인 이벤트"));
    }

    #[test]
    fn follow_up_header_and_candidate_normalization_behaves_consistently() {
        assert_eq!(
            markdown_header_text("### Next Steps"),
            Some("next steps".to_string())
        );
        assert!(is_follow_up_section_header("next steps"));
        assert!(normalize_follow_up_candidate("## 남은 리스크").is_none());
    }

    #[test]
    fn split_backlog_gate_detection_requires_runtime_control_split_backlog_keywords() {
        let positive = sample_task("runtime_control.rs 분할 백로그 승인 게이트 확인", &[]);
        assert!(task_requires_runtime_control_split_backlog_gate(&positive));

        let dod_only_positive = sample_task(
            "승인 게이트 확인",
            &["후속 액션: runtime_control.rs 분할 백로그를 directive로 등록"],
        );
        assert!(task_requires_runtime_control_split_backlog_gate(
            &dod_only_positive
        ));

        let missing_split = sample_task("runtime_control.rs 백로그 승인 게이트 확인", &[]);
        assert!(!task_requires_runtime_control_split_backlog_gate(
            &missing_split
        ));

        let missing_runtime_control = sample_task("승인 게이트 분할 백로그 확인", &[]);
        assert!(!task_requires_runtime_control_split_backlog_gate(
            &missing_runtime_control
        ));
    }

    #[test]
    fn split_backlog_gate_detection_accepts_runtime_control_hyphen_and_english_variants() {
        let hyphenated = sample_task("runtime-control.rs split backlog gate", &[]);
        assert!(task_requires_runtime_control_split_backlog_gate(
            &hyphenated
        ));

        let spaced = sample_task("runtime control.rs split backlog gate", &[]);
        assert!(task_requires_runtime_control_split_backlog_gate(&spaced));
    }

    #[test]
    fn split_backlog_gate_detection_is_case_insensitive_for_english_keywords() {
        let uppercase = sample_task("RUNTIME-CONTROL.RS SPLIT BACKLOG GATE", &[]);
        assert!(task_requires_runtime_control_split_backlog_gate(&uppercase));

        let mixed_case_dod = sample_task(
            "승인 게이트 확인",
            &["Runtime_Control.RS Split Backlog 후속 검토"],
        );
        assert!(task_requires_runtime_control_split_backlog_gate(
            &mixed_case_dod
        ));
    }

    #[test]
    fn split_backlog_gate_detection_accepts_distributed_keywords_between_title_and_dod() {
        let distributed = sample_task(
            "runtime_control.rs 승인 게이트 확인",
            &["split backlog 준비"],
        );
        assert!(task_requires_runtime_control_split_backlog_gate(
            &distributed
        ));

        let distributed_korean =
            sample_task("runtime_control.rs 승인 게이트 확인", &["분할 백로그 준비"]);
        assert!(task_requires_runtime_control_split_backlog_gate(
            &distributed_korean
        ));
    }

    #[test]
    fn follow_up_instruction_detection_supports_marker_and_keyword_signals() {
        let marker = "[follow-up:work-123]";
        assert!(is_runtime_control_split_backlog_follow_up_instruction(
            "[FOLLOW-UP:work-123] COMPOUND 후속 작업 착수",
            "work-123",
            marker,
        ));
        assert!(is_runtime_control_split_backlog_follow_up_instruction(
            "work-123 runtime_control.rs 분할 백로그를 후속 directive로 등록",
            "work-123",
            marker,
        ));
        assert!(!is_runtime_control_split_backlog_follow_up_instruction(
            "work-123 관련 일반 공지",
            "work-123",
            marker,
        ));
        assert!(!is_runtime_control_split_backlog_follow_up_instruction(
            "runtime_control.rs split backlog 후속 directive 등록",
            "work-123",
            marker,
        ));
    }

    #[test]
    fn normalize_follow_up_seed_title_removes_duplicate_prefix_and_related_suffix() {
        let normalized = normalize_follow_up_seed_title(
            "후속 작업 진행 요청: 후속 작업 진행 요청: [프로젝트 방향성] (related: work-123)",
        );
        assert_eq!(normalized, "[프로젝트 방향성]");
    }

    #[test]
    fn normalize_follow_up_seed_title_handles_newline_and_upper_related_suffix() {
        let normalized = normalize_follow_up_seed_title(
            "후속 작업 진행 요청:\n후속 작업 진행 요청: [프로젝트 방향성] (RELATED: work-123)",
        );
        assert_eq!(normalized, "[프로젝트 방향성]");
    }

    #[test]
    fn follow_up_directive_draft_uses_normalized_title() {
        let draft = build_follow_up_directive_draft(
            "work-999",
            "후속 작업 진행 요청: 후속 작업 진행 요청: [프로젝트 방향성] (related: work-123)",
            &[],
        );
        assert!(draft.contains(&format!(
            "{} [프로젝트 방향성]",
            super::FOLLOW_UP_REQUEST_PREFIX
        )));
        assert!(!draft.contains("후속 작업 진행 요청: 후속 작업 진행 요청:"));
        assert!(draft.contains("- relatedTitle: [프로젝트 방향성]"));
        assert!(draft.contains("scope: src/"));
        assert!(!draft.contains("코드 변경 없이"));
    }

    #[test]
    fn normalize_follow_up_seed_title_handles_colon_spacing_and_fullwidth_colon() {
        let normalized = normalize_follow_up_seed_title(
            "후속 작업 진행 요청 : 후속 작업 진행 요청： [프로젝트 방향성] (related: work-123)",
        );
        assert_eq!(normalized, "[프로젝트 방향성]");
    }

    #[test]
    fn normalize_follow_up_seed_title_does_not_strip_without_colon() {
        let normalized = normalize_follow_up_seed_title(
            "후속 작업 진행 요청 [프로젝트 방향성] (related: work-123)",
        );
        assert_eq!(normalized, "후속 작업 진행 요청 [프로젝트 방향성]");
    }

    #[test]
    fn normalize_follow_up_seed_title_strips_repeated_prefix_with_mixed_whitespace() {
        let normalized = normalize_follow_up_seed_title(
            " \n후속 작업 진행 요청:\t후속 작업 진행 요청 :\n[프로젝트 방향성] (related: work-123)",
        );
        assert_eq!(normalized, "[프로젝트 방향성]");
    }
}
