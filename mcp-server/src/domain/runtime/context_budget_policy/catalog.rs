use super::model::{
    NumericAdjustment, RuntimeContextBudget, RuntimeOrgLevel, RuntimeStage, StageBudgetAdjustment,
};

pub fn base_budget_profile(org_level: RuntimeOrgLevel) -> RuntimeContextBudget {
    match org_level {
        RuntimeOrgLevel::Chief => RuntimeContextBudget {
            rag_top_k: 5,
            rag_query_max_chars: 1_800,
            rag_context_max_chars: 10_000,
            rag_context_max_lines: 24,
            rag_context_line_max_chars: 520,
            llm_guideline_max_chars: 42_000,
            rag_hint_max_chars: 360,
            stage_message_max_chars: 1_200,
            command_max_chars: 24_000,
            history_output_excerpt_max_chars: 18_000,
        },
        RuntimeOrgLevel::Lead => RuntimeContextBudget {
            rag_top_k: 5,
            rag_query_max_chars: 1_700,
            rag_context_max_chars: 9_000,
            rag_context_max_lines: 22,
            rag_context_line_max_chars: 500,
            llm_guideline_max_chars: 38_000,
            rag_hint_max_chars: 340,
            stage_message_max_chars: 1_100,
            command_max_chars: 22_000,
            history_output_excerpt_max_chars: 16_000,
        },
        RuntimeOrgLevel::Member => RuntimeContextBudget {
            rag_top_k: 4,
            rag_query_max_chars: 1_600,
            rag_context_max_chars: 8_200,
            rag_context_max_lines: 20,
            rag_context_line_max_chars: 460,
            llm_guideline_max_chars: 34_000,
            rag_hint_max_chars: 320,
            stage_message_max_chars: 1_000,
            command_max_chars: 20_000,
            history_output_excerpt_max_chars: 14_000,
        },
    }
}

pub fn stage_budget_adjustment(stage: RuntimeStage) -> StageBudgetAdjustment {
    match stage {
        RuntimeStage::Plan => plan_adjustment(),
        RuntimeStage::Review => review_adjustment(),
        RuntimeStage::AdditionalWork => additional_work_adjustment(),
        RuntimeStage::Compound | RuntimeStage::CycleEnd => compact_stage_adjustment(),
        RuntimeStage::Work => StageBudgetAdjustment::identity(),
    }
}

const fn plan_adjustment() -> StageBudgetAdjustment {
    StageBudgetAdjustment {
        rag_top_k: NumericAdjustment::increase(1, 8),
        rag_query_max_chars: NumericAdjustment::increase(220, 2_600),
        rag_context_max_chars: NumericAdjustment::increase(1_800, 15_000),
        rag_context_max_lines: NumericAdjustment::increase(4, 30),
        rag_context_line_max_chars: NumericAdjustment::increase(80, 640),
        llm_guideline_max_chars: NumericAdjustment::increase(5_000, 64_000),
        rag_hint_max_chars: NumericAdjustment::increase(80, 520),
        stage_message_max_chars: NumericAdjustment::increase(160, 1_800),
        command_max_chars: NumericAdjustment::increase(5_000, 36_000),
        history_output_excerpt_max_chars: NumericAdjustment::increase(2_500, 28_000),
    }
}

const fn review_adjustment() -> StageBudgetAdjustment {
    StageBudgetAdjustment {
        rag_top_k: NumericAdjustment::increase(1, 8),
        rag_query_max_chars: NumericAdjustment::increase(180, 2_600),
        rag_context_max_chars: NumericAdjustment::increase(2_000, 15_000),
        rag_context_max_lines: NumericAdjustment::increase(4, 30),
        rag_context_line_max_chars: NumericAdjustment::increase(70, 640),
        llm_guideline_max_chars: NumericAdjustment::increase(5_600, 64_000),
        rag_hint_max_chars: NumericAdjustment::increase(64, 520),
        stage_message_max_chars: NumericAdjustment::increase(140, 1_800),
        command_max_chars: NumericAdjustment::increase(4_200, 36_000),
        history_output_excerpt_max_chars: NumericAdjustment::increase(3_200, 28_000),
    }
}

const fn additional_work_adjustment() -> StageBudgetAdjustment {
    StageBudgetAdjustment {
        rag_top_k: NumericAdjustment::identity(),
        rag_query_max_chars: NumericAdjustment::increase(120, 2_600),
        rag_context_max_chars: NumericAdjustment::increase(1_200, 15_000),
        rag_context_max_lines: NumericAdjustment::increase(3, 30),
        rag_context_line_max_chars: NumericAdjustment::identity(),
        llm_guideline_max_chars: NumericAdjustment::increase(4_000, 64_000),
        rag_hint_max_chars: NumericAdjustment::identity(),
        stage_message_max_chars: NumericAdjustment::identity(),
        command_max_chars: NumericAdjustment::increase(3_600, 36_000),
        history_output_excerpt_max_chars: NumericAdjustment::increase(2_200, 28_000),
    }
}

const fn compact_stage_adjustment() -> StageBudgetAdjustment {
    StageBudgetAdjustment {
        rag_top_k: NumericAdjustment::decrease(1, 3),
        rag_query_max_chars: NumericAdjustment::decrease(120, 900),
        rag_context_max_chars: NumericAdjustment::decrease(500, 5_000),
        rag_context_max_lines: NumericAdjustment::decrease(2, 12),
        rag_context_line_max_chars: NumericAdjustment::decrease(60, 300),
        llm_guideline_max_chars: NumericAdjustment::decrease(2_000, 22_000),
        rag_hint_max_chars: NumericAdjustment::decrease(40, 220),
        stage_message_max_chars: NumericAdjustment::decrease(120, 700),
        command_max_chars: NumericAdjustment::decrease(3_000, 14_000),
        history_output_excerpt_max_chars: NumericAdjustment::increase(2_800, 32_000),
    }
}
