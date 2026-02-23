use std::collections::HashSet;

use super::entities::WorkTask;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RagTokenProfile {
    pub rag_top_k: &'static str,
    pub rag_query_max_chars: usize,
    pub rag_context_max_chars: usize,
    pub rag_context_max_lines: usize,
    pub rag_context_line_max_chars: usize,
    pub llm_guideline_max_chars: usize,
    pub rag_hint_max_chars: usize,
    pub stage_message_max_chars: usize,
}

pub fn rag_token_profile(role: &str, stage: &str) -> RagTokenProfile {
    let mut profile = match role {
        "chief" => RagTokenProfile {
            rag_top_k: "4",
            rag_query_max_chars: 320,
            rag_context_max_chars: 2_600,
            rag_context_max_lines: 8,
            rag_context_line_max_chars: 220,
            llm_guideline_max_chars: 11_000,
            rag_hint_max_chars: 120,
            stage_message_max_chars: 250,
        },
        "member" => RagTokenProfile {
            rag_top_k: "2",
            rag_query_max_chars: 220,
            rag_context_max_chars: 1_450,
            rag_context_max_lines: 5,
            rag_context_line_max_chars: 150,
            llm_guideline_max_chars: 7_800,
            rag_hint_max_chars: 90,
            stage_message_max_chars: 190,
        },
        _ => RagTokenProfile {
            rag_top_k: "3",
            rag_query_max_chars: 270,
            rag_context_max_chars: 2_000,
            rag_context_max_lines: 6,
            rag_context_line_max_chars: 180,
            llm_guideline_max_chars: 9_300,
            rag_hint_max_chars: 105,
            stage_message_max_chars: 220,
        },
    };

    let guideline_delta = match stage {
        "PLAN" => 700,
        "WORK" => -1_100,
        "REVIEW" => 220,
        "COMPOUND" => -1_250,
        _ => 0,
    };
    let context_delta = guideline_delta / 4;
    profile.llm_guideline_max_chars = apply_budget_delta(
        profile.llm_guideline_max_chars,
        guideline_delta,
        6_300,
        12_800,
    );
    profile.rag_context_max_chars =
        apply_budget_delta(profile.rag_context_max_chars, context_delta, 1_200, 3_200);

    let line_delta = match stage {
        "PLAN" => 1,
        "REVIEW" => 1,
        "COMPOUND" => -1,
        _ => 0,
    };
    profile.rag_context_max_lines =
        apply_i32_budget_delta(profile.rag_context_max_lines as i32, line_delta, 3, 12) as usize;

    let message_delta = match stage {
        "PLAN" => 20,
        "WORK" => -20,
        "COMPOUND" => -35,
        _ => 0,
    };
    profile.stage_message_max_chars =
        apply_budget_delta(profile.stage_message_max_chars, message_delta, 150, 300);

    profile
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
    let profile = rag_token_profile(role, stage);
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

fn apply_budget_delta(base: usize, delta: i32, min: usize, max: usize) -> usize {
    let adjusted = if delta >= 0 {
        base.saturating_add(delta as usize)
    } else {
        base.saturating_sub((-delta) as usize)
    };
    adjusted.clamp(min, max)
}

fn apply_i32_budget_delta(base: i32, delta: i32, min: i32, max: i32) -> i32 {
    (base + delta).clamp(min, max)
}

#[cfg(test)]
mod tests {
    use super::{
        build_rag_query_for_stage, compact_multiline_context, extract_rag_hint_line,
        rag_token_profile, truncate_with_ellipsis,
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
    fn token_profile_scales_by_role_and_stage() {
        let chief_plan = rag_token_profile("chief", "PLAN");
        let member_work = rag_token_profile("member", "WORK");

        assert!(chief_plan.rag_context_max_chars > member_work.rag_context_max_chars);
        assert!(chief_plan.llm_guideline_max_chars > member_work.llm_guideline_max_chars);
    }

    #[test]
    fn build_rag_query_compacts_dod_and_applies_budget() {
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
