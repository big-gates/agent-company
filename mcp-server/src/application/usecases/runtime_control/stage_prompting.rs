use crate::{
    application::ports::outbound::RuntimeUserAgent,
    domain::runtime::{
        agent_instruction::{
            agent_instruction_profile, compact_list_items, compact_title, parse_bulleted_items,
            render_bulleted_items, stage_report_focus_hint,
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
    let profile = agent_instruction_profile(agent.org_level.as_str(), stage);
    let compacted_title = compact_title(task.title.as_str(), profile.max_title_chars);
    let compacted_dod_items =
        compact_list_items(&task.dod, profile.max_dod_items, profile.max_dod_item_chars);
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
        profile.max_required_output_items,
        profile.max_dod_item_chars,
    );
    let required_outputs = render_bulleted_items(&compacted_required_outputs);
    let collaboration_instruction = compact_title(
        stage_collaboration_instruction(stage),
        profile.max_dod_item_chars,
    );
    let reporting_hint = stage_report_focus_hint(stage);
    let work_role_instruction = build_work_role_instruction(stage, agent, task);
    let cycle_end_commit_instruction = build_cycle_end_commit_instruction(stage);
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
- 실행 보고 원칙: {reporting_hint}\n\
{work_role_instruction_block}\
\n\
권장 산출물(현재 stage 기준):\n\
{required_outputs}\n\
\n\
지시:\n\
1) 현재 workdir에서 실제 파일 수정/생성을 통해 제목과 DoD를 충족하세요.\n\
2) 필요한 검증 명령을 실행하고 실패 시 원인을 수정하세요.\n\
3) 산출물 문서(계획서·리뷰 보고서·통합 결과 등)는 outputDir에 저장하세요.\n\
{cycle_end_commit_instruction}\
4) 현재 브랜치를 기준으로 작업하며, git 브랜치/워크트리 조작은 금지합니다.\n\
   - 금지: git switch/checkout -b/worktree/rebase/cherry-pick\n\
5) .agentCompany/state, .agentCompany/logs, .agentCompany/tasks 파일을 직접 보정하지 마세요.\n\
6) 루트 템플릿 경로(knowledge-base/, rag-agent-core/)는 런타임 자동 실행에서 수정하지 마세요.\n\
   - 정책/지식 문서는 outputDir에 기록하고, 런타임 반영 경로는 .agentCompany/knowledge-base만 사용하세요.\n\
7) WORK 완료 근거는 반드시 아래를 충족하세요.\n\
   - 프로젝트 소스 파일(.agentCompany/ 밖) 1개 이상 변경(artifact-only 금지)\n\
8) 마지막 응답은 반드시 아래 형식으로 작성하세요.\n\
- 변경 요약\n\
- 변경 파일 목록(파일 경로 명시 필수)\n\
- 실행/검증 명령과 결과(성공/실패 포함)\n\
- 남은 리스크",
        work_id = task.work_id,
        role = agent.role_name,
        agent_name = agent.display_name,
        title = compacted_title,
        output_dir = output_dir,
        collaboration_instruction = collaboration_instruction,
        required_outputs = required_outputs,
        reporting_hint = reporting_hint,
        cycle_end_commit_instruction = cycle_end_commit_instruction,
        work_role_instruction_block = work_role_instruction_block,
    )
}

fn build_work_role_instruction(stage: &str, agent: &RuntimeUserAgent, task: &WorkTask) -> String {
    if stage != "WORK" {
        return String::new();
    }

    match agent.org_level.as_str() {
        "lead" => {
            let plan_dir = format!(".agentCompany/work/{}/plan", task.work_id);
            format!(
                "- Chief가 PLAN 단계에서 작성한 실행 계획이 `{plan_dir}/` 하위에 있습니다.\n\
- 반드시 먼저 해당 디렉토리의 `execution-plan.md`와 `chief-brief.md`를 읽으세요.\n\
- Workstream 위임 표의 Owner(role 이름)를 그대로 사용해 work-breakdown.md를 작성하세요.\n\
- 파일 잠금 전략(동일 파일 동시 수정 금지)을 명시하고 순서를 선언하세요.",
                plan_dir = plan_dir,
            )
        }
        "member" => {
            let lead_breakdown_hint = if let Some(lead_id) = agent.reports_to.as_deref() {
                format!(
                    "- Lead의 작업 분할 계획을 반드시 먼저 읽으세요:\n\
  경로: `.agentCompany/work/{work_id}/work/{lead_id}/work-breakdown.md`\n\
- 해당 파일에서 본인 role({role})에 할당된 담당 범위를 확인하고 그 범위만 수행하세요.\n",
                    work_id = task.work_id,
                    lead_id = lead_id,
                    role = agent.role_name,
                )
            } else {
                "- `.agentCompany/work/` 하위 lead의 work-breakdown.md를 찾아 본인 role의 담당 범위를 확인하세요.\n"
                    .to_string()
            };
            format!(
                "{}\
- lead의 계획된 담당 범위만 수행하고, 다른 멤버 범위를 임의 수정하지 마세요.\n\
- 충돌 가능 파일을 발견하면 즉시 lead에게 재배정을 요청하고 근거를 남기세요.\n\
- 본인 담당 범위의 검증 로그를 outputDir에 분리 기록하세요.",
                lead_breakdown_hint
            )
        }
        _ => String::new(),
    }
}

fn build_cycle_end_commit_instruction(stage: &str) -> &'static str {
    if stage == "COMPOUND" {
        "3-1) 사이클 종료(CYCLE_END) 전에는 반드시 본인이 수정한 파일만 스테이징하여 커밋하고, 커밋 해시를 최종 보고에 포함하세요.\n"
    } else {
        ""
    }
}
