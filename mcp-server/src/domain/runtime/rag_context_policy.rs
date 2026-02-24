use std::collections::HashSet;

use super::{
    context_budget_policy::{
        RuntimeStage, resolve_org_level, resolve_runtime_stage, runtime_context_budget,
    },
    entities::WorkTask,
};

pub fn normalize_stage_for_rag(stage: &str) -> Option<&'static str> {
    resolve_runtime_stage(stage).rag_stage()
}

pub fn build_rag_query_for_stage(task: &WorkTask, role: &str, stage: &str) -> String {
    let budget = runtime_context_budget(role, stage);
    let role_token = resolve_org_level(role).as_search_token();
    let stage_kind = resolve_runtime_stage(stage);
    let stage_token = stage_kind.as_search_token();
    let dod = compact_dod_terms(&task.dod, stage_kind);
    let title = task.title.trim();
    let base = if dod.is_empty() {
        format!("{role_token} {stage_token} {title}")
    } else {
        format!("{role_token} {stage_token} {title} {dod}")
    };
    truncate_with_ellipsis(base.trim(), budget.rag_query_max_chars)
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

fn compact_dod_terms(lines: &[String], stage: RuntimeStage) -> String {
    let max_items = dod_query_item_limit(stage);
    let mut seen = HashSet::<String>::new();
    let mut compacted = Vec::new();

    for line in lines {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        let dedupe_key = trimmed.to_ascii_lowercase();
        if !seen.insert(dedupe_key) {
            continue;
        }

        compacted.push(trimmed.to_string());
        if compacted.len() >= max_items {
            break;
        }
    }

    compacted.join(" ")
}

fn dod_query_item_limit(stage: RuntimeStage) -> usize {
    match stage {
        RuntimeStage::Plan | RuntimeStage::Review => 4,
        RuntimeStage::Work | RuntimeStage::AdditionalWork => 3,
        RuntimeStage::Compound | RuntimeStage::CycleEnd => 2,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        build_rag_query_for_stage, compact_multiline_context, extract_rag_hint_line,
        normalize_stage_for_rag, truncate_with_ellipsis,
    };
    use crate::domain::runtime::{
        context_budget_policy::runtime_context_budget, entities::WorkTask,
    };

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
        let chief = runtime_context_budget("chief", "PLAN");
        let member = runtime_context_budget("member", "WORK");

        assert!(chief.rag_context_max_chars > member.rag_context_max_chars);
        assert!(chief.llm_guideline_max_chars > member.llm_guideline_max_chars);
    }

    #[test]
    fn build_rag_query_compacts_dod_and_applies_profile_limit() {
        let task = sample_task(
            "refactor runtime orchestrator",
            vec![
                "",
                "  split modules  ",
                "split modules",
                "add tests",
                "ship docs",
                "validate logs",
            ],
        );
        let query = build_rag_query_for_stage(&task, "lead", "WORK");

        assert!(query.contains("lead work refactor runtime orchestrator"));
        assert!(query.contains("split modules add tests ship docs"));
        assert!(!query.contains("validate logs"));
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

    #[test]
    fn normalize_stage_for_rag_accepts_noisy_case() {
        assert_eq!(normalize_stage_for_rag(" plan "), Some("plan"));
        assert_eq!(normalize_stage_for_rag("Additional-Work"), None);
    }
}
