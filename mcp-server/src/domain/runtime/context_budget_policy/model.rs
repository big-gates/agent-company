#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuntimeContextBudget {
    pub rag_top_k: usize,
    pub rag_query_max_chars: usize,
    pub rag_context_max_chars: usize,
    pub rag_context_max_lines: usize,
    pub rag_context_line_max_chars: usize,
    pub llm_guideline_max_chars: usize,
    pub rag_hint_max_chars: usize,
    pub stage_message_max_chars: usize,
    pub command_max_chars: usize,
    pub history_output_excerpt_max_chars: usize,
}

impl RuntimeContextBudget {
    pub fn tuned(self, adjustment: StageBudgetAdjustment) -> Self {
        adjustment.apply(self)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeOrgLevel {
    Chief,
    Lead,
    Member,
}

impl RuntimeOrgLevel {
    pub fn as_search_token(self) -> &'static str {
        match self {
            Self::Chief => "chief",
            Self::Lead => "lead",
            Self::Member => "member",
        }
    }
}

pub fn resolve_org_level(value: &str) -> RuntimeOrgLevel {
    match value.trim().to_ascii_lowercase().as_str() {
        "chief" => RuntimeOrgLevel::Chief,
        "member" => RuntimeOrgLevel::Member,
        _ => RuntimeOrgLevel::Lead,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeStage {
    Plan,
    Work,
    Review,
    AdditionalWork,
    Compound,
    CycleEnd,
}

impl RuntimeStage {
    pub fn as_search_token(self) -> &'static str {
        match self {
            Self::Plan => "plan",
            Self::Work => "work",
            Self::Review => "review",
            Self::AdditionalWork => "additional_work",
            Self::Compound => "compound",
            Self::CycleEnd => "cycle_end",
        }
    }

    pub fn rag_stage(self) -> Option<&'static str> {
        match self {
            Self::Plan => Some("plan"),
            Self::Work => Some("work"),
            Self::Review => Some("review"),
            Self::Compound => Some("compound"),
            Self::AdditionalWork | Self::CycleEnd => None,
        }
    }
}

pub fn resolve_runtime_stage(value: &str) -> RuntimeStage {
    match normalize_stage_key(value).as_str() {
        "PLAN" => RuntimeStage::Plan,
        "WORK" => RuntimeStage::Work,
        "REVIEW" => RuntimeStage::Review,
        "ADDITIONAL_WORK" => RuntimeStage::AdditionalWork,
        "COMPOUND" => RuntimeStage::Compound,
        "CYCLE_END" => RuntimeStage::CycleEnd,
        _ => RuntimeStage::Work,
    }
}

#[derive(Debug, Clone, Copy)]
pub struct StageBudgetAdjustment {
    pub(crate) rag_top_k: NumericAdjustment,
    pub(crate) rag_query_max_chars: NumericAdjustment,
    pub(crate) rag_context_max_chars: NumericAdjustment,
    pub(crate) rag_context_max_lines: NumericAdjustment,
    pub(crate) rag_context_line_max_chars: NumericAdjustment,
    pub(crate) llm_guideline_max_chars: NumericAdjustment,
    pub(crate) rag_hint_max_chars: NumericAdjustment,
    pub(crate) stage_message_max_chars: NumericAdjustment,
    pub(crate) command_max_chars: NumericAdjustment,
    pub(crate) history_output_excerpt_max_chars: NumericAdjustment,
}

impl StageBudgetAdjustment {
    pub const fn identity() -> Self {
        Self {
            rag_top_k: NumericAdjustment::identity(),
            rag_query_max_chars: NumericAdjustment::identity(),
            rag_context_max_chars: NumericAdjustment::identity(),
            rag_context_max_lines: NumericAdjustment::identity(),
            rag_context_line_max_chars: NumericAdjustment::identity(),
            llm_guideline_max_chars: NumericAdjustment::identity(),
            rag_hint_max_chars: NumericAdjustment::identity(),
            stage_message_max_chars: NumericAdjustment::identity(),
            command_max_chars: NumericAdjustment::identity(),
            history_output_excerpt_max_chars: NumericAdjustment::identity(),
        }
    }

    fn apply(self, budget: RuntimeContextBudget) -> RuntimeContextBudget {
        RuntimeContextBudget {
            rag_top_k: self.rag_top_k.apply(budget.rag_top_k),
            rag_query_max_chars: self.rag_query_max_chars.apply(budget.rag_query_max_chars),
            rag_context_max_chars: self
                .rag_context_max_chars
                .apply(budget.rag_context_max_chars),
            rag_context_max_lines: self
                .rag_context_max_lines
                .apply(budget.rag_context_max_lines),
            rag_context_line_max_chars: self
                .rag_context_line_max_chars
                .apply(budget.rag_context_line_max_chars),
            llm_guideline_max_chars: self
                .llm_guideline_max_chars
                .apply(budget.llm_guideline_max_chars),
            rag_hint_max_chars: self.rag_hint_max_chars.apply(budget.rag_hint_max_chars),
            stage_message_max_chars: self
                .stage_message_max_chars
                .apply(budget.stage_message_max_chars),
            command_max_chars: self.command_max_chars.apply(budget.command_max_chars),
            history_output_excerpt_max_chars: self
                .history_output_excerpt_max_chars
                .apply(budget.history_output_excerpt_max_chars),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct NumericAdjustment {
    delta: isize,
    min: usize,
    max: usize,
}

impl NumericAdjustment {
    pub const fn identity() -> Self {
        Self {
            delta: 0,
            min: 0,
            max: usize::MAX,
        }
    }

    pub const fn increase(delta: usize, max: usize) -> Self {
        Self {
            delta: delta as isize,
            min: 0,
            max,
        }
    }

    pub const fn decrease(delta: usize, min: usize) -> Self {
        Self {
            delta: -(delta as isize),
            min,
            max: usize::MAX,
        }
    }

    fn apply(self, value: usize) -> usize {
        if self.delta >= 0 {
            value
                .saturating_add(self.delta as usize)
                .clamp(self.min, self.max)
        } else {
            value
                .saturating_sub((-self.delta) as usize)
                .clamp(self.min, self.max)
        }
    }
}

fn normalize_stage_key(value: &str) -> String {
    let normalized = value
        .trim()
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() {
                ch.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect::<String>();

    normalized
        .split('_')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("_")
}
