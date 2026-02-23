use std::collections::HashSet;

use super::token_budget::truncate_with_ellipsis;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AgentInstructionBudget {
    pub max_title_chars: usize,
    pub max_dod_items: usize,
    pub max_dod_item_chars: usize,
    pub max_required_output_items: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AgentResponseBudget {
    pub max_response_chars: usize,
    pub max_change_items: usize,
    pub max_verification_items: usize,
    pub max_risk_items: usize,
}

pub fn agent_instruction_budget(org_level: &str, stage: &str) -> AgentInstructionBudget {
    let mut budget = match org_level {
        "chief" => AgentInstructionBudget {
            max_title_chars: 180,
            max_dod_items: 8,
            max_dod_item_chars: 160,
            max_required_output_items: 5,
        },
        "member" => AgentInstructionBudget {
            max_title_chars: 120,
            max_dod_items: 5,
            max_dod_item_chars: 120,
            max_required_output_items: 4,
        },
        _ => AgentInstructionBudget {
            max_title_chars: 150,
            max_dod_items: 6,
            max_dod_item_chars: 140,
            max_required_output_items: 4,
        },
    };

    match stage {
        "WORK" => {
            budget.max_dod_items = budget.max_dod_items.saturating_sub(1).max(4);
            budget.max_title_chars = budget.max_title_chars.saturating_sub(20).max(80);
        }
        "REVIEW" => {
            budget.max_required_output_items = budget.max_required_output_items.min(3);
        }
        "COMPOUND" => {
            budget.max_dod_items = budget.max_dod_items.saturating_sub(2).max(3);
            budget.max_required_output_items = budget.max_required_output_items.min(3);
        }
        _ => {}
    }

    budget
}

pub fn agent_response_budget(org_level: &str, stage: &str) -> AgentResponseBudget {
    let mut budget = match org_level {
        "chief" => AgentResponseBudget {
            max_response_chars: 1_700,
            max_change_items: 4,
            max_verification_items: 4,
            max_risk_items: 3,
        },
        "member" => AgentResponseBudget {
            max_response_chars: 1_100,
            max_change_items: 3,
            max_verification_items: 2,
            max_risk_items: 2,
        },
        _ => AgentResponseBudget {
            max_response_chars: 1_350,
            max_change_items: 3,
            max_verification_items: 3,
            max_risk_items: 2,
        },
    };

    match stage {
        "PLAN" => {
            budget.max_response_chars = budget.max_response_chars.saturating_add(120);
        }
        "WORK" => {
            budget.max_response_chars = budget.max_response_chars.saturating_sub(130);
            budget.max_verification_items = budget.max_verification_items.saturating_add(1).min(4);
        }
        "REVIEW" => {
            budget.max_risk_items = budget.max_risk_items.saturating_add(1).min(4);
        }
        "COMPOUND" => {
            budget.max_response_chars = budget.max_response_chars.saturating_sub(220).max(880);
            budget.max_change_items = budget.max_change_items.min(3);
            budget.max_verification_items = budget.max_verification_items.min(3);
        }
        _ => {}
    }

    budget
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

pub fn stage_token_efficiency_hint(stage: &str) -> &'static str {
    match stage {
        "PLAN" => "결정 근거와 위임 포인트만 남기고 설명 중복을 제거하세요.",
        "WORK" => "코드 변경 근거/검증 결과/리스크만 보고하고 서술형 반복을 금지하세요.",
        "REVIEW" => "회귀 가능성과 승인 판단 근거 중심으로 간결하게 작성하세요.",
        "COMPOUND" => "최종 통합 결과와 후속 액션 1개만 남기고 나머지는 산출물 링크로 대체하세요.",
        _ => "핵심 실행 근거만 남기고 장문 설명을 피하세요.",
    }
}

pub fn render_response_budget_hint(org_level: &str, stage: &str) -> String {
    let budget = agent_response_budget(org_level, stage);
    format!(
        "최종 응답은 {}자 이내, 변경 요약 {}개 이내, 검증 결과 {}개 이내, 리스크 {}개 이내로 유지하세요.",
        budget.max_response_chars,
        budget.max_change_items,
        budget.max_verification_items,
        budget.max_risk_items
    )
}

fn normalize_whitespace(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::{
        agent_instruction_budget, agent_response_budget, compact_list_items, compact_title,
        parse_bulleted_items, render_bulleted_items, render_response_budget_hint,
        stage_token_efficiency_hint,
    };

    #[test]
    fn budget_varies_by_org_level_and_stage() {
        let chief_plan = agent_instruction_budget("chief", "PLAN");
        let member_work = agent_instruction_budget("member", "WORK");

        assert!(chief_plan.max_dod_items >= member_work.max_dod_items);
        assert!(chief_plan.max_title_chars > member_work.max_title_chars);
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
    fn stage_hint_is_defined() {
        assert!(stage_token_efficiency_hint("WORK").contains("검증"));
    }

    #[test]
    fn response_budget_scales_by_role_and_stage() {
        let chief_plan = agent_response_budget("chief", "PLAN");
        let member_compound = agent_response_budget("member", "COMPOUND");

        assert!(chief_plan.max_response_chars > member_compound.max_response_chars);
        assert!(chief_plan.max_change_items >= member_compound.max_change_items);
    }

    #[test]
    fn response_budget_hint_contains_limits() {
        let hint = render_response_budget_hint("lead", "WORK");
        assert!(hint.contains("최종 응답은"));
        assert!(hint.contains("검증 결과"));
    }
}
