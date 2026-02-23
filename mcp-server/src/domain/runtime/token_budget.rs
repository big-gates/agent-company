use super::entities::WorkTask;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RagTokenProfile {
    pub rag_top_k: &'static str,
    pub rag_query_max_chars: usize,
    pub rag_context_max_chars: usize,
    pub llm_guideline_max_chars: usize,
    pub rag_hint_max_chars: usize,
    pub stage_message_max_chars: usize,
}

pub fn rag_token_profile(role: &str, stage: &str) -> RagTokenProfile {
    let mut profile = match role {
        "chief" => RagTokenProfile {
            rag_top_k: "5",
            rag_query_max_chars: 360,
            rag_context_max_chars: 3_000,
            llm_guideline_max_chars: 12_400,
            rag_hint_max_chars: 140,
            stage_message_max_chars: 280,
        },
        "member" => RagTokenProfile {
            rag_top_k: "2",
            rag_query_max_chars: 240,
            rag_context_max_chars: 1_800,
            llm_guideline_max_chars: 9_000,
            rag_hint_max_chars: 100,
            stage_message_max_chars: 220,
        },
        _ => RagTokenProfile {
            rag_top_k: "3",
            rag_query_max_chars: 300,
            rag_context_max_chars: 2_400,
            llm_guideline_max_chars: 11_000,
            rag_hint_max_chars: 120,
            stage_message_max_chars: 240,
        },
    };

    let guideline_delta = match stage {
        "PLAN" => 800,
        "WORK" => -900,
        "REVIEW" => 300,
        "COMPOUND" => -1_100,
        _ => 0,
    };
    let context_delta = guideline_delta / 4;
    profile.llm_guideline_max_chars = apply_budget_delta(
        profile.llm_guideline_max_chars,
        guideline_delta,
        7_200,
        14_000,
    );
    profile.rag_context_max_chars =
        apply_budget_delta(profile.rag_context_max_chars, context_delta, 1_400, 3_600);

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

fn apply_budget_delta(base: usize, delta: i32, min: usize, max: usize) -> usize {
    let adjusted = if delta >= 0 {
        base.saturating_add(delta as usize)
    } else {
        base.saturating_sub((-delta) as usize)
    };
    adjusted.clamp(min, max)
}

#[cfg(test)]
mod tests {
    use super::{
        build_rag_query_for_stage, extract_rag_hint_line, rag_token_profile, truncate_with_ellipsis,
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
