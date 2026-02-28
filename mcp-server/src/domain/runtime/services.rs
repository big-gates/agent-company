use super::entities::WorkTask;

pub const ROLE_PROMPT_VERSION: &str = "2026-02-20-r1";
pub const STAGE_PLAN: &str = "PLAN";
pub const STAGE_WORK: &str = "WORK";
pub const STAGE_REVIEW: &str = "REVIEW";
pub const STAGE_COMPOUND: &str = "COMPOUND";
pub const STAGES: [&str; 4] = [STAGE_PLAN, STAGE_WORK, STAGE_REVIEW, STAGE_COMPOUND];

pub const TASK_STATUS_PENDING: &str = "pending";
pub const TASK_STATUS_PLANNING: &str = "planning";
pub const TASK_STATUS_WORKING: &str = "working";
pub const TASK_STATUS_REVIEWING: &str = "reviewing";
pub const TASK_STATUS_COMPOUNDING: &str = "compounding";

pub fn normalize_stage(stage: &str) -> &str {
    match stage {
        STAGE_PLAN => STAGE_PLAN,
        STAGE_WORK => STAGE_WORK,
        STAGE_REVIEW => STAGE_REVIEW,
        STAGE_COMPOUND => STAGE_COMPOUND,
        _ => stage,
    }
}

pub fn stage_level(stage: &str) -> &'static str {
    if normalize_stage(stage) == STAGE_REVIEW {
        "warning"
    } else {
        "info"
    }
}

pub fn transition_task_status(task: &mut WorkTask, stage: &str) {
    task.status = match normalize_stage(stage) {
        STAGE_PLAN => TASK_STATUS_PLANNING,
        STAGE_WORK => TASK_STATUS_WORKING,
        STAGE_REVIEW => TASK_STATUS_REVIEWING,
        // COMPOUND는 통합 실행이 끝난 뒤 done으로 전환한다.
        STAGE_COMPOUND => TASK_STATUS_COMPOUNDING,
        _ => TASK_STATUS_PENDING,
    }
    .to_string();
}

pub fn default_stage_message(task: &WorkTask, stage: &str) -> String {
    format!("{} {} 단계 진행", task.work_id, normalize_stage(stage))
}

pub fn role_prompt(role: &str) -> &'static str {
    match role {
        "chief" => {
            "당신의 역할은 chief다. 우선순위/리스크/승인 게이트 중심으로 결정한다. 정책 위반 가능성 또는 Plan Drift 신호를 먼저 탐지한다."
        }
        "lead" => {
            "당신의 역할은 lead다. 작업 분해, 완료 조건(DoD), 검증 단계 명확화를 책임진다. 구현은 member에게 위임하고, 직접 코드 수정은 예외적으로 최소 범위에서만 수행한다."
        }
        _ => {
            "당신의 역할은 member다. 구현 진행/이슈/증빙을 구체적으로 보고한다. 실행 불가 항목은 즉시 차단 사유와 대안을 남긴다."
        }
    }
}

pub fn stage_prompt(stage: &str) -> &'static str {
    match normalize_stage(stage) {
        STAGE_PLAN => "핵심 목표와 DoD를 짧게 정렬하고 다음 실행 단계를 제시한다.",
        STAGE_WORK => "현재 구현 행동과 즉시 수행할 다음 액션을 명시한다.",
        STAGE_REVIEW => "리스크/회귀 여부를 점검하고 보완이 필요한 포인트를 제시한다.",
        STAGE_COMPOUND => "결과를 표준 자산으로 축적할 항목을 정리하고 후속 개선 1개를 제안한다.",
        _ => "현재 상태를 간결하게 요약하고 다음 행동을 제시한다.",
    }
}

pub fn stage_collaboration_instruction(stage: &str) -> &'static str {
    match normalize_stage(stage) {
        STAGE_PLAN => {
            "Chief가 목표/DoD를 확정하고 Lead에게 실행 계획을 위임한다. 위임 근거와 책임자를 명시한다."
        }
        STAGE_WORK => {
            "Lead가 Member 작업을 조율하고, Member 결과를 통합해 검증 가능한 실행 결과를 남긴다."
        }
        STAGE_REVIEW => {
            "Lead/Chief가 실행 증빙을 교차 검토하고 회귀/리스크를 판단해 승인 또는 추가 작업을 결정한다."
        }
        STAGE_COMPOUND => {
            "Chief가 리뷰 결과를 통합해 CEO 보고용 최종 결과를 확정하고 후속 액션을 정리한다."
        }
        _ => "조직 체계(chief -> lead -> member)를 유지하며 실행/검증/보고를 기록한다.",
    }
}

pub fn stage_required_outputs(stage: &str) -> &'static str {
    match normalize_stage(stage) {
        STAGE_PLAN => "- chief-brief.md\n- execution-plan.md",
        STAGE_WORK => "- lead-member-execution.md\n- verification-log.md",
        STAGE_REVIEW => "- review-report.md\n- risk-register.md",
        STAGE_COMPOUND => "- final-integration.md\n- output.md",
        _ => "- output.md",
    }
}
