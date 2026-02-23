use crate::{
    application::ports::outbound::RuntimeUserAgent,
    domain::runtime::services::{stage_collaboration_instruction, stage_required_outputs},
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
    let dod_lines = if task.dod.is_empty() {
        "- 없음".to_string()
    } else {
        task.dod
            .iter()
            .map(|item| format!("- {}", item))
            .collect::<Vec<_>>()
            .join("\n")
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
        title = task.title,
        output_dir = output_dir,
        collaboration_instruction = stage_collaboration_instruction(stage),
        required_outputs = stage_required_outputs(stage),
    )
}
