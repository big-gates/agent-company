use std::collections::HashSet;

use super::rag_context_policy::truncate_with_ellipsis;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AgentInstructionProfile {
    pub max_title_chars: usize,
    pub max_dod_items: usize,
    pub max_dod_item_chars: usize,
    pub max_required_output_items: usize,
}

pub fn agent_instruction_profile(org_level: &str, _stage: &str) -> AgentInstructionProfile {
    match org_level {
        "chief" => AgentInstructionProfile {
            max_title_chars: 180,
            max_dod_items: 8,
            max_dod_item_chars: 160,
            max_required_output_items: 5,
        },
        "member" => AgentInstructionProfile {
            max_title_chars: 120,
            max_dod_items: 5,
            max_dod_item_chars: 120,
            max_required_output_items: 4,
        },
        _ => AgentInstructionProfile {
            max_title_chars: 150,
            max_dod_items: 6,
            max_dod_item_chars: 140,
            max_required_output_items: 4,
        },
    }
}

pub fn compact_title(value: &str, max_chars: usize) -> String {
    let normalized = normalize_whitespace(value);
    truncate_with_ellipsis(&normalized, max_chars)
}

pub fn compact_list_items(
    items: &[String],
    max_items: usize,
    max_item_chars: usize,
) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut compacted = Vec::new();

    for item in items {
        let normalized = normalize_whitespace(item);
        if normalized.is_empty() {
            continue;
        }
        let lowered = normalized.to_lowercase();
        if !seen.insert(lowered) {
            continue;
        }
        compacted.push(truncate_with_ellipsis(&normalized, max_item_chars));
        if compacted.len() >= max_items {
            break;
        }
    }

    compacted
}

pub fn parse_bulleted_items(raw: &str) -> Vec<String> {
    raw.lines()
        .map(str::trim)
        .map(|line| line.trim_start_matches('-').trim())
        .filter(|line| !line.is_empty())
        .map(str::to_string)
        .collect()
}

pub fn render_bulleted_items(items: &[String]) -> String {
    if items.is_empty() {
        return "- 없음".to_string();
    }

    items
        .iter()
        .map(|item| format!("- {item}"))
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn stage_report_focus_hint(stage: &str) -> &'static str {
    match stage {
        "PLAN" => "결정 근거와 위임 포인트를 명확히 보고하세요.",
        "WORK" => "코드 변경 근거, 검증 결과, 잔여 리스크를 빠짐없이 보고하세요.",
        "REVIEW" => "회귀 가능성과 승인 판단 근거를 중심으로 보고하세요.",
        "COMPOUND" => "최종 통합 결과와 즉시 실행할 후속 액션을 보고하세요.",
        _ => "핵심 실행 근거를 간결하게 보고하세요.",
    }
}

fn normalize_whitespace(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::{
        agent_instruction_profile, compact_list_items, compact_title, parse_bulleted_items,
        render_bulleted_items, stage_report_focus_hint,
    };

    #[test]
    fn profile_is_role_based() {
        let chief_plan = agent_instruction_profile("chief", "PLAN");
        let member_work = agent_instruction_profile("member", "WORK");
        let lead_plan = agent_instruction_profile("lead", "PLAN");
        let lead_compound = agent_instruction_profile("lead", "COMPOUND");

        assert!(chief_plan.max_dod_items >= member_work.max_dod_items);
        assert!(chief_plan.max_title_chars > member_work.max_title_chars);
        assert_eq!(lead_plan.max_dod_items, lead_compound.max_dod_items);
        assert_eq!(lead_plan.max_title_chars, lead_compound.max_title_chars);
    }

    #[test]
    fn compact_list_items_deduplicates_and_truncates() {
        let items = vec![
            "  add   tests ".to_string(),
            "Add tests".to_string(),
            "document regression strategy".to_string(),
        ];

        let compacted = compact_list_items(&items, 5, 12);
        assert_eq!(
            compacted,
            vec!["add tests".to_string(), "document ...".to_string()]
        );
    }

    #[test]
    fn compact_title_normalizes_whitespace() {
        let title = compact_title("  refactor   runtime   orchestration  ", 20);
        assert_eq!(title, "refactor runtime ...");
    }

    #[test]
    fn parse_and_render_bulleted_items_roundtrip() {
        let parsed = parse_bulleted_items("- a\n- b");
        assert_eq!(parsed, vec!["a".to_string(), "b".to_string()]);
        assert_eq!(render_bulleted_items(&parsed), "- a\n- b");
    }

    #[test]
    fn stage_focus_hint_is_defined() {
        assert!(stage_report_focus_hint("WORK").contains("검증"));
    }
}
