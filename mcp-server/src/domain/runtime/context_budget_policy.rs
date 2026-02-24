mod catalog;
mod model;

pub use model::RuntimeContextBudget;
pub(crate) use model::{RuntimeOrgLevel, RuntimeStage, resolve_org_level, resolve_runtime_stage};

use catalog::{base_budget_profile, stage_budget_adjustment};

pub fn runtime_context_budget(org_level: &str, stage: &str) -> RuntimeContextBudget {
    let org_level = resolve_org_level(org_level);
    let stage = resolve_runtime_stage(stage);
    base_budget_profile(org_level).tuned(stage_budget_adjustment(stage))
}

#[cfg(test)]
mod tests {
    use super::runtime_context_budget;

    #[test]
    fn budget_scales_by_role() {
        let chief_plan = runtime_context_budget("chief", "PLAN");
        let member_work = runtime_context_budget("member", "WORK");

        assert!(chief_plan.rag_context_max_chars > member_work.rag_context_max_chars);
        assert!(chief_plan.llm_guideline_max_chars > member_work.llm_guideline_max_chars);
        assert!(chief_plan.command_max_chars > member_work.command_max_chars);
    }

    #[test]
    fn review_stage_allocates_more_context_than_work() {
        let work = runtime_context_budget("lead", "WORK");
        let review = runtime_context_budget("lead", "REVIEW");

        assert!(review.rag_context_max_chars > work.rag_context_max_chars);
        assert!(review.rag_context_max_lines > work.rag_context_max_lines);
        assert!(review.history_output_excerpt_max_chars > work.history_output_excerpt_max_chars);
    }

    #[test]
    fn cycle_end_uses_compound_tuning() {
        let compound = runtime_context_budget("lead", "COMPOUND");
        let cycle_end = runtime_context_budget("lead", "CYCLE_END");

        assert_eq!(compound, cycle_end);
    }

    #[test]
    fn parsing_is_case_insensitive_and_trimmed() {
        let normalized = runtime_context_budget("  MEMBER  ", " review ");
        let expected = runtime_context_budget("member", "REVIEW");

        assert_eq!(normalized, expected);
    }
}
