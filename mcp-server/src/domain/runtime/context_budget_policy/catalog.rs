use super::model::{
    NumericAdjustment, RuntimeContextBudget, RuntimeOrgLevel, RuntimeStage, StageBudgetAdjustment,
};

pub fn base_budget_profile(org_level: RuntimeOrgLevel) -> RuntimeContextBudget {
    match org_level {
        RuntimeOrgLevel::Chief => RuntimeContextBudget {
            rag_top_k: 4,
            rag_query_max_chars: 360,
            rag_context_max_chars: 3_000,
            rag_context_max_lines: 10,
            rag_context_line_max_chars: 240,
            llm_guideline_max_chars: 12_400,
            rag_hint_max_chars: 140,
            stage_message_max_chars: 300,
            command_max_chars: 3_900,
            history_output_excerpt_max_chars: 12_000,
        },
        RuntimeOrgLevel::Lead => RuntimeContextBudget {
            rag_top_k: 4,
            rag_query_max_chars: 320,
            rag_context_max_chars: 2_600,
            rag_context_max_lines: 8,
            rag_context_line_max_chars: 220,
            llm_guideline_max_chars: 11_200,
            rag_hint_max_chars: 130,
            stage_message_max_chars: 280,
            command_max_chars: 3_400,
            history_output_excerpt_max_chars: 10_000,
        },
        RuntimeOrgLevel::Member => RuntimeContextBudget {
            rag_top_k: 3,
            rag_query_max_chars: 280,
            rag_context_max_chars: 2_200,
            rag_context_max_lines: 7,
            rag_context_line_max_chars: 200,
            llm_guideline_max_chars: 9_800,
            rag_hint_max_chars: 120,
            stage_message_max_chars: 260,
            command_max_chars: 3_000,
            history_output_excerpt_max_chars: 8_200,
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
        rag_top_k: NumericAdjustment::increase(1, 6),
        rag_query_max_chars: NumericAdjustment::increase(40, 520),
        rag_context_max_chars: NumericAdjustment::increase(300, 4_200),
        rag_context_max_lines: NumericAdjustment::increase(1, 14),
        rag_context_line_max_chars: NumericAdjustment::increase(20, 320),
        llm_guideline_max_chars: NumericAdjustment::increase(1_000, 16_000),
        rag_hint_max_chars: NumericAdjustment::increase(15, 220),
        stage_message_max_chars: NumericAdjustment::increase(20, 420),
        command_max_chars: NumericAdjustment::increase(350, 4_800),
        history_output_excerpt_max_chars: NumericAdjustment::increase(800, 15_000),
    }
}

const fn review_adjustment() -> StageBudgetAdjustment {
    StageBudgetAdjustment {
        rag_top_k: NumericAdjustment::increase(1, 6),
        rag_query_max_chars: NumericAdjustment::increase(20, 520),
        rag_context_max_chars: NumericAdjustment::increase(420, 4_200),
        rag_context_max_lines: NumericAdjustment::increase(2, 14),
        rag_context_line_max_chars: NumericAdjustment::increase(15, 320),
        llm_guideline_max_chars: NumericAdjustment::increase(1_400, 16_000),
        rag_hint_max_chars: NumericAdjustment::increase(10, 220),
        stage_message_max_chars: NumericAdjustment::increase(15, 420),
        command_max_chars: NumericAdjustment::increase(220, 4_800),
        history_output_excerpt_max_chars: NumericAdjustment::increase(1_000, 15_000),
    }
}

const fn additional_work_adjustment() -> StageBudgetAdjustment {
    StageBudgetAdjustment {
        rag_top_k: NumericAdjustment::identity(),
        rag_query_max_chars: NumericAdjustment::increase(20, 520),
        rag_context_max_chars: NumericAdjustment::increase(220, 4_200),
        rag_context_max_lines: NumericAdjustment::increase(1, 14),
        rag_context_line_max_chars: NumericAdjustment::identity(),
        llm_guideline_max_chars: NumericAdjustment::increase(600, 16_000),
        rag_hint_max_chars: NumericAdjustment::identity(),
        stage_message_max_chars: NumericAdjustment::identity(),
        command_max_chars: NumericAdjustment::increase(180, 4_800),
        history_output_excerpt_max_chars: NumericAdjustment::increase(600, 15_000),
    }
}

const fn compact_stage_adjustment() -> StageBudgetAdjustment {
    StageBudgetAdjustment {
        rag_top_k: NumericAdjustment::decrease(1, 2),
        rag_query_max_chars: NumericAdjustment::decrease(60, 180),
        rag_context_max_chars: NumericAdjustment::decrease(420, 1_600),
        rag_context_max_lines: NumericAdjustment::decrease(1, 5),
        rag_context_line_max_chars: NumericAdjustment::decrease(20, 160),
        llm_guideline_max_chars: NumericAdjustment::decrease(900, 7_600),
        rag_hint_max_chars: NumericAdjustment::decrease(10, 80),
        stage_message_max_chars: NumericAdjustment::decrease(40, 200),
        command_max_chars: NumericAdjustment::decrease(320, 2_200),
        history_output_excerpt_max_chars: NumericAdjustment::increase(1_800, 16_000),
    }
}
