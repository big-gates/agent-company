use crate::domain::errors::DomainError;

use super::entities::WorkTask;

pub const ROLE_PROMPT_VERSION: &str = "2026-02-20-r1";
pub const STAGES: [&str; 4] = ["PLAN", "WORK", "REVIEW", "COMPOUND"];

pub fn stage_agent(stage: &str) -> Result<&'static str, DomainError> {
    match stage {
        "PLAN" => Ok("chief-tech"),
        "WORK" => Ok("implementation-engineer"),
        "REVIEW" => Ok("lead"),
        "COMPOUND" => Ok("chief-integration"),
        _ => Err(DomainError::UnsupportedStage(stage.to_string())),
    }
}

pub fn stage_level(stage: &str) -> &'static str {
    if stage == "REVIEW" {
        "warning"
    } else {
        "info"
    }
}

pub fn transition_task_status(task: &mut WorkTask, stage: &str) {
    task.status = match stage {
        "PLAN" => "planning",
        "WORK" => "working",
        "REVIEW" => "reviewing",
        "COMPOUND" => "done",
        _ => "pending",
    }
    .to_string();
}

pub fn default_stage_message(task: &WorkTask, stage: &str) -> String {
    format!("{} {} 단계 진행", task.work_id, stage)
}

pub fn role_from_agent(agent: &str) -> &'static str {
    match agent {
        "chief-tech" | "chief-integration" => "chief",
        "lead" => "lead",
        "implementation-engineer" => "member",
        _ => {
            if agent.contains("chief") {
                "chief"
            } else if agent.contains("lead") {
                "lead"
            } else {
                "member"
            }
        }
    }
}

pub fn role_prompt(role: &str) -> &'static str {
    match role {
        "chief" => {
            "당신의 역할은 chief다. 우선순위/리스크/승인 게이트 중심으로 결정한다. 정책 위반 가능성 또는 Plan Drift 신호를 먼저 탐지한다."
        }
        "lead" => {
            "당신의 역할은 lead다. 작업 분해, 완료 조건(DoD), 검증 단계 명확화를 책임진다. 모호한 요구는 실행 가능한 작업 단위로 재구성한다."
        }
        _ => {
            "당신의 역할은 member다. 구현 진행/이슈/증빙을 구체적으로 보고한다. 실행 불가 항목은 즉시 차단 사유와 대안을 남긴다."
        }
    }
}

pub fn stage_prompt(stage: &str) -> &'static str {
    match stage {
        "PLAN" => "핵심 목표와 DoD를 짧게 정렬하고 다음 실행 단계를 제시한다.",
        "WORK" => "현재 구현 행동과 즉시 수행할 다음 액션을 명시한다.",
        "REVIEW" => "리스크/회귀 여부를 점검하고 보완이 필요한 포인트를 제시한다.",
        "COMPOUND" => "결과를 표준 자산으로 축적할 항목을 정리하고 후속 개선 1개를 제안한다.",
        _ => "현재 상태를 간결하게 요약하고 다음 행동을 제시한다.",
    }
}

pub fn sample_tasks() -> Vec<WorkTask> {
    vec![
        WorkTask {
            work_id: "work-frontend-001".to_string(),
            title: "Agent Registry 생성/편집 흐름 개선".to_string(),
            dod: vec![
                "폼 검증".to_string(),
                "오류 표시".to_string(),
                "반응형 레이아웃".to_string(),
            ],
            assignee: "implementation-engineer".to_string(),
            status: "pending".to_string(),
        },
        WorkTask {
            work_id: "work-goalboard-002".to_string(),
            title: "Goal Board DnD 상태 전이 로그화".to_string(),
            dod: vec![
                "상태 전이 기록".to_string(),
                "차단 상태 원인 필드".to_string(),
                "UI 표시".to_string(),
            ],
            assignee: "implementation-engineer".to_string(),
            status: "pending".to_string(),
        },
        WorkTask {
            work_id: "work-observe-003".to_string(),
            title: "Sentry + OTel 클라이언트 관측 기본선 적용".to_string(),
            dod: vec![
                "초기화 분리".to_string(),
                "환경값 주입".to_string(),
                "오류 캡처 검증".to_string(),
            ],
            assignee: "implementation-engineer".to_string(),
            status: "pending".to_string(),
        },
    ]
}
