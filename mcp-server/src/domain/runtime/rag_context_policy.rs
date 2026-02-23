use std::collections::HashSet;

use super::entities::WorkTask;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RagContextProfile {
    pub rag_top_k: &'static str,
    pub rag_query_max_chars: usize,
    pub rag_context_max_chars: usize,
    pub rag_context_max_lines: usize,
    pub rag_context_line_max_chars: usize,
    pub llm_guideline_max_chars: usize,
    pub rag_hint_max_chars: usize,
    pub stage_message_max_chars: usize,
}

pub fn rag_context_profile(role: &str) -> RagContextProfile {
    match role {
        "chief" => RagContextProfile {
            rag_top_k: "4",
            rag_query_max_chars: 360,
            rag_context_max_chars: 3_000,
            rag_context_max_lines: 10,
            rag_context_line_max_chars: 240,
            llm_guideline_max_chars: 12_400,
            rag_hint_max_chars: 140,
            stage_message_max_chars: 300,
        },
        "member" => RagContextProfile {
            rag_top_k: "3",
            rag_query_max_chars: 280,
            rag_context_max_chars: 2_200,
            rag_context_max_lines: 7,
            rag_context_line_max_chars: 200,
            llm_guideline_max_chars: 9_800,
            rag_hint_max_chars: 120,
            stage_message_max_chars: 260,
        },
        _ => RagContextProfile {
            rag_top_k: "4",
            rag_query_max_chars: 320,
            rag_context_max_chars: 2_600,
            rag_context_max_lines: 8,
            rag_context_line_max_chars: 220,
            llm_guideline_max_chars: 11_200,
            rag_hint_max_chars: 130,
            stage_message_max_chars: 280,
        },
    }
}

pub fn normalize_stage_for_rag(stage: &str) -> Option<&'static str> {
    match stage {
        "PLAN" => Some("plan"),
        "WORK" => Some("work"),
        "REVIEW" => Some("review"),
        "COMPOUND" => Some("compound"),
        _ => None,
    }
}

pub fn build_rag_query_for_stage(task: &WorkTask, role: &str, stage: &str) -> String {
    let profile = rag_context_profile(role);
    let dod = task
        .dod
        .iter()
        .map(|line| line.trim())
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let base = format!("{role} {stage} {} {dod}", task.title);
    truncate_with_ellipsis(base.trim(), profile.rag_query_max_chars)
}

pub fn compact_multiline_context(raw: &str, max_lines: usize, max_line_chars: usize) -> String {
    if max_lines == 0 || max_line_chars == 0 {
        return String::new();
    }

    let mut seen = HashSet::<String>::new();
    let mut lines = Vec::<String>::new();

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || is_rag_metadata_line(trimmed) {
            continue;
        }

        let normalized = trimmed
            .trim_start_matches(|ch: char| {
                ch.is_ascii_digit() || ch == '.' || ch == ')' || ch == '-' || ch == '•' || ch == ' '
            })
            .trim();
        if normalized.is_empty() || is_rag_metadata_line(normalized) {
            continue;
        }

        let compacted = truncate_with_ellipsis(normalized, max_line_chars);
        if !seen.insert(compacted.to_lowercase()) {
            continue;
        }

        lines.push(compacted);
        if lines.len() >= max_lines {
            break;
        }
    }

    lines.join("\n")
}

pub fn extract_rag_hint_line(rag_excerpt: &str, max_chars: usize) -> Option<String> {
    let preferred = rag_excerpt
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .find(|line| {
            !line.starts_with("RRF:")
                && !line.starts_with('[')
                && !line
                    .chars()
                    .next()
                    .is_some_and(|first| first.is_ascii_digit())
        })
        .or_else(|| {
            rag_excerpt
                .lines()
                .map(str::trim)
                .find(|line| !line.is_empty())
        })?;

    let normalized = preferred
        .trim_start_matches(|ch: char| ch.is_ascii_digit() || ch == '.' || ch == ' ')
        .trim();
    if normalized.is_empty() {
        return None;
    }

    Some(truncate_with_ellipsis(normalized, max_chars))
}

pub fn truncate_with_ellipsis(value: &str, max_len: usize) -> String {
    if value.chars().count() <= max_len {
        return value.to_string();
    }
    if max_len <= 3 {
        return value.chars().take(max_len).collect();
    }
    let keep = max_len - 3;
    let mut truncated = value.chars().take(keep).collect::<String>();
    truncated.push_str("...");
    truncated
}

fn is_rag_metadata_line(line: &str) -> bool {
    line.starts_with("검색:")
        || line.starts_with("역할:")
        || line.starts_with("단계:")
        || line.starts_with("도메인:")
        || line.starts_with("RRF:")
        || line.starts_with("[")
}

#[cfg(test)]
mod tests {
    use super::{
        build_rag_query_for_stage, compact_multiline_context, extract_rag_hint_line,
        rag_context_profile, truncate_with_ellipsis,
    };
    use crate::domain::runtime::entities::WorkTask;

    fn sample_task(title: &str, dod: Vec<&str>) -> WorkTask {
        WorkTask {
            work_id: "work-1".to_string(),
            title: title.to_string(),
            dod: dod.into_iter().map(str::to_string).collect(),
            assignee: "lead".to_string(),
            status: "working".to_string(),
            directive_id: None,
            risk_level: None,
            due_by: None,
        }
    }

    #[test]
    fn context_profile_scales_by_role() {
        let chief = rag_context_profile("chief");
        let member = rag_context_profile("member");

        assert!(chief.rag_context_max_chars > member.rag_context_max_chars);
        assert!(chief.llm_guideline_max_chars > member.llm_guideline_max_chars);
    }

    #[test]
    fn build_rag_query_compacts_dod_and_applies_profile_limit() {
        let task = sample_task(
            "refactor runtime orchestrator",
            vec!["", "  split modules  ", "add tests"],
        );
        let query = build_rag_query_for_stage(&task, "lead", "WORK");

        assert!(query.contains("lead WORK refactor runtime orchestrator"));
        assert!(query.contains("split modules add tests"));
    }

    #[test]
    fn compact_multiline_context_drops_metadata_and_deduplicates() {
        let raw = "검색: query\nRRF: 0.99\n1. 핵심 내용\n핵심 내용\n보조 내용";
        let compacted = compact_multiline_context(raw, 4, 40);

        assert_eq!(compacted, "핵심 내용\n보조 내용");
    }

    #[test]
    fn extract_hint_prioritizes_content_lines() {
        let excerpt = "RRF: 0.99\n1. metadata\n실행 가능한 핵심 힌트입니다.";
        let hint = extract_rag_hint_line(excerpt, 40);

        assert_eq!(hint.as_deref(), Some("실행 가능한 핵심 힌트입니다."));
    }

    #[test]
    fn truncate_with_ellipsis_handles_short_max() {
        assert_eq!(truncate_with_ellipsis("abcdef", 3), "abc");
    }
}
