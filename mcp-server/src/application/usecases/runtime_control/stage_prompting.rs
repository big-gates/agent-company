use crate::{
    application::ports::outbound::RuntimeUserAgent,
    domain::runtime::{
        agent_instruction::{
            agent_instruction_budget, compact_list_items, compact_title, parse_bulleted_items,
            render_bulleted_items, render_response_budget_hint, stage_token_efficiency_hint,
        },
        services::{stage_collaboration_instruction, stage_required_outputs},
    },
};

use crate::domain::runtime::entities::WorkTask;

pub(super) fn build_auto_stage_command(
    task: &WorkTask,
    stage: &str,
    agent: &RuntimeUserAgent,
    operating_mode: &str,
    policy_hash: &str,
    output_dir: &str,
) -> String {
    let budget = agent_instruction_budget(agent.org_level.as_str(), stage);
    let compacted_title = compact_title(task.title.as_str(), budget.max_title_chars);
    let compacted_dod_items =
        compact_list_items(&task.dod, budget.max_dod_items, budget.max_dod_item_chars);
    let mut dod_lines = render_bulleted_items(&compacted_dod_items);
    if task.dod.len() > compacted_dod_items.len() {
        dod_lines.push_str("\n- 나머지 DoD는 outputDir 산출물에 압축 보고");
    }

    let required_output_items = parse_bulleted_items(stage_required_outputs(stage))
        .into_iter()
        .map(|item| item.to_string())
        .collect::<Vec<_>>();
    let compacted_required_outputs = compact_list_items(
        &required_output_items,
        budget.max_required_output_items,
        budget.max_dod_item_chars,
    );
    let required_outputs = render_bulleted_items(&compacted_required_outputs);
    let collaboration_instruction = compact_title(
        stage_collaboration_instruction(stage),
        budget.max_dod_item_chars,
    );
    let token_hint = stage_token_efficiency_hint(stage);
    let response_budget_hint = render_response_budget_hint(agent.org_level.as_str(), stage);
    let work_role_instruction = build_work_role_instruction(stage, agent);
    let work_role_instruction_block = if work_role_instruction.is_empty() {
        String::new()
    } else {
        format!("\nWORK 역할 지침:\n{}\n", work_role_instruction)
    };

    format!(
        "Virtual AI Agent Company 자동 실행 지시.\n\
stage={stage}\n\
workId={work_id}\n\
role={role}\n\
agent={agent_name}\n\
operatingMode={operating_mode}\n\
policyHash={policy_hash}\n\
title={title}\n\
outputDir={output_dir}\n\
DoD:\n\
{dod_lines}\n\
\n\
협업 규칙:\n\
- chief -> lead -> member 보고 체계를 준수하세요.\n\
- {collaboration_instruction}\n\
- 토큰 최적화: {token_hint} {response_budget_hint}\n\
{work_role_instruction_block}\
\n\
권장 산출물(현재 stage 기준):\n\
{required_outputs}\n\
\n\
지시:\n\
1) 현재 workdir에서 실제 파일 수정/생성을 통해 제목과 DoD를 충족하세요.\n\
2) 필요한 검증 명령을 실행하고 실패 시 원인을 수정하세요.\n\
3) 산출물 문서(계획서·리뷰 보고서·통합 결과 등)는 outputDir에 저장하세요.\n\
4) .agentCompany/state, .agentCompany/logs, .agentCompany/tasks 파일을 직접 보정하지 마세요.\n\
5) WORK 완료 근거는 아래 중 하나를 반드시 충족하세요.\n\
   - 프로젝트 소스 파일(.agentCompany/ 밖) 1개 이상 변경\n\
   - 코드 변경이 불필요한 과업이면 outputDir 하위 산출물 파일 1개 이상 변경\n\
6) 마지막 응답은 반드시 아래 형식으로 작성하세요.\n\
- 변경 요약\n\
- 변경 파일 목록\n\
- 실행/검증 명령과 결과\n\
- 남은 리스크",
        work_id = task.work_id,
        role = agent.role_name,
        agent_name = agent.display_name,
        title = compacted_title,
        output_dir = output_dir,
        collaboration_instruction = collaboration_instruction,
        required_outputs = required_outputs,
        token_hint = token_hint,
        response_budget_hint = response_budget_hint,
        work_role_instruction_block = work_role_instruction_block,
    )
}

fn build_work_role_instruction(stage: &str, agent: &RuntimeUserAgent) -> String {
    if stage != "WORK" {
        return String::new();
    }

    match agent.org_level.as_str() {
        "lead" => "- 먼저 실행 충돌 방지 계획(work-breakdown.md)을 outputDir에 작성하세요.\n\
- 멤버별 담당 범위(파일/모듈), 목표, 검증 기준을 분리해 정의하세요.\n\
- 파일 잠금 전략(동일 파일 동시 수정 금지)을 명시하고 순서를 선언하세요."
            .to_string(),
        "member" => {
            "- lead의 계획된 담당 범위만 우선 수행하고, 다른 멤버 범위를 임의 수정하지 마세요.\n\
- 충돌 가능 파일을 발견하면 즉시 lead에게 재배정을 요청하고 근거를 남기세요.\n\
- 본인 담당 범위의 검증 로그를 outputDir에 분리 기록하세요."
                .to_string()
        }
        _ => String::new(),
    }
}
