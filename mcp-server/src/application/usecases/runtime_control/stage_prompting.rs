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
    rag_excerpt: Option<&str>,
    plan_context: Option<&str>,
    retry_context: Option<&str>,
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
    let goal_line = task
        .goal
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| compact_title(value, 220))
        .unwrap_or_else(|| compacted_title.clone());
    let target_files_lines = if task.target_files.is_empty() {
        "- (미지정) 작업 시작 전 실제 수정 파일 경로를 명시".to_string()
    } else {
        render_bulleted_items(&compact_list_items(
            &task.target_files,
            6,
            profile.max_dod_item_chars,
        ))
    };
    let verification_lines = if task.verification_commands.is_empty() {
        "- (미지정) 적절한 검증 명령을 직접 선정해 실행".to_string()
    } else {
        render_bulleted_items(&compact_list_items(
            &task.verification_commands,
            6,
            profile.max_dod_item_chars,
        ))
    };
    let non_goals_lines = if task.non_goals.is_empty() {
        "- (없음) 작업 중 비범위 항목이 생기면 즉시 명시".to_string()
    } else {
        render_bulleted_items(&compact_list_items(
            &task.non_goals,
            4,
            profile.max_dod_item_chars,
        ))
    };

    // RAG context: pass through directly (already truncated by RAG engine)
    let rag_context_block = rag_excerpt
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.to_string())
        .unwrap_or_else(|| "조회 결과 없음".to_string());

    let work_role_instruction = build_work_role_instruction(stage, agent, task);
    let cycle_end_commit_instruction = build_cycle_end_commit_instruction(stage);
    let work_role_instruction_block = if work_role_instruction.is_empty() {
        String::new()
    } else {
        format!("\nWORK 역할 지침:\n{}\n", work_role_instruction)
    };

    // PLAN context block (injected for WORK and REVIEW stages)
    let plan_context_block = plan_context
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| {
            format!(
                "\n[PLAN Stage Output — 이 계획을 기반으로 작업하세요]\n{}\n",
                value
            )
        })
        .unwrap_or_default();

    // Retry context block (injected on retry attempts)
    let retry_context_block = retry_context
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| {
            format!(
                "\n[재시도 컨텍스트 — 이전 실행 실패 원인]\n{}\n위 문제를 반드시 해결하고 재실행하세요.\n",
                value
            )
        })
        .unwrap_or_default();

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
\n\
[최우선 작업 정보]\n\
Directive Goal:\n\
- {goal_line}\n\
\n\
Target Files:\n\
{target_files_lines}\n\
\n\
Verification Commands:\n\
{verification_lines}\n\
\n\
DoD:\n\
{dod_lines}\n\
\n\
Non-Goals:\n\
{non_goals_lines}\n\
{plan_context_block}\
{retry_context_block}\
\n\
[참고 컨텍스트]\n\
RAG Context Excerpt (role/stage):\n\
{rag_context_block}\n\
{work_role_instruction_block}\
\n\
[실행 규칙]\n\
협업 규칙:\n\
- chief -> lead -> member 보고 체계를 준수하세요.\n\
- {collaboration_instruction}\n\
- 실행 보고 원칙: {reporting_hint}\n\
\n\
권장 산출물(현재 stage 기준):\n\
{required_outputs}\n\
\n\
지시:\n\
1) 현재 workdir에서 실제 파일 수정/생성을 통해 제목과 DoD를 충족하세요.\n\
2) 필요한 검증 명령을 실행하고 실패 시 원인을 수정하세요.\n\
3) 산출물 문서(계획서·리뷰 보고서·통합 결과 등)는 outputDir에 저장하세요.\n\
{cycle_end_commit_instruction}\
4) 금지: git branch/worktree 조작(switch/checkout -b/worktree/rebase/cherry-pick) / .agentCompany 상태파일 직접수정 / 루트 템플릿 경로(knowledge-base/, rag-agent-core/) 변경\n\
5) WORK 완료 근거: 프로젝트 소스 파일(.agentCompany/ 밖) 1개 이상 변경 필수(artifact-only 금지)\n\
6) 마지막 응답은 반드시 아래 형식으로 작성하세요.\n\
- 변경 요약\n\
- 변경 파일 목록(파일 경로 명시 필수)\n\
- 실행/검증 명령과 결과(성공/실패 포함)\n\
- 남은 리스크",
        work_id = task.work_id,
        role = agent.role_name,
        agent_name = agent.display_name,
        title = compacted_title,
        output_dir = output_dir,
        goal_line = goal_line,
        target_files_lines = target_files_lines,
        verification_lines = verification_lines,
        non_goals_lines = non_goals_lines,
        dod_lines = dod_lines,
        rag_context_block = rag_context_block,
        collaboration_instruction = collaboration_instruction,
        required_outputs = required_outputs,
        reporting_hint = reporting_hint,
        cycle_end_commit_instruction = cycle_end_commit_instruction,
        work_role_instruction_block = work_role_instruction_block,
        plan_context_block = plan_context_block,
        retry_context_block = retry_context_block,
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
- lead의 1차 임무는 분해/위임/검증 계획 수립입니다. 직접 구현보다 멤버 병렬 실행 설계를 우선하세요.\n\
- Workstream 위임 표의 Owner(role 이름)를 그대로 사용해 work-breakdown.md를 작성하세요.\n\
- 파일 잠금 전략(동일 파일 동시 수정 금지)을 명시하고 순서를 선언하세요.\n\
- 직접 코드 수정은 기본적으로 지양하고, 멤버에게 파일 경계 기준으로 위임하세요.\n\
- 예외적으로 직접 수정이 필요할 때만 최소 변경(가급적 단일 파일/핵심 라인)으로 처리하고 근거를 outputDir에 남기세요.\n\
- outputDir에 `work-breakdown.md`(담당 범위), `member-handoff.md`(위임 지시), `verification-plan.md`(검증 명령) 3개를 우선 작성하세요.",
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

#[cfg(test)]
mod tests {
    use super::build_auto_stage_command;
    use crate::{
        application::ports::outbound::RuntimeUserAgent, domain::runtime::entities::WorkTask,
    };

    fn sample_task() -> WorkTask {
        WorkTask {
            work_id: "work-abc".to_string(),
            title: "워크플로우 최적화".to_string(),
            dod: vec!["속도 개선".to_string()],
            goal: None,
            target_files: Vec::new(),
            verification_commands: Vec::new(),
            non_goals: Vec::new(),
            assignee: "chief-1".to_string(),
            status: "working".to_string(),
            directive_id: None,
            risk_level: None,
            due_by: None,
        }
    }

    fn sample_agent(org_level: &str) -> RuntimeUserAgent {
        RuntimeUserAgent {
            id: format!("{org_level}-1"),
            r#type: "codex".to_string(),
            display_name: format!("{org_level}-agent"),
            persona_summary: "test".to_string(),
            org_level: org_level.to_string(),
            role_name: format!("{org_level}-role"),
            primary_goal: "goal".to_string(),
            reports_to: Some("chief-1".to_string()),
            created_at: "2026-02-25T00:00:00Z".to_string(),
            tone: None,
            strengths: Vec::new(),
            limitations: Vec::new(),
            primary_kpis: Vec::new(),
        }
    }

    #[test]
    fn work_lead_instruction_is_delegation_first() {
        let command = build_auto_stage_command(
            &sample_task(),
            "WORK",
            &sample_agent("lead"),
            "governed",
            "policy-hash",
            ".agentCompany/work/work-abc/work/lead-1",
            Some("Lead는 work-breakdown 기반으로 멤버 위임을 우선한다."),
            None,
            None,
        );

        assert!(command.contains("lead의 1차 임무는 분해/위임/검증 계획 수립입니다."));
        assert!(command.contains("직접 코드 수정은 기본적으로 지양"));
        assert!(command.contains("work-breakdown.md"));
        assert!(command.contains("member-handoff.md"));
        assert!(command.contains("RAG Context Excerpt"));
    }

    #[test]
    fn goal_appears_before_dod_in_prompt() {
        let mut task = sample_task();
        task.goal = Some("테스트 목표".to_string());
        task.dod = vec!["완료 기준 항목".to_string()];

        let command = build_auto_stage_command(
            &task,
            "WORK",
            &sample_agent("chief"),
            "governed",
            "policy-hash",
            ".agentCompany/work/work-abc/work/chief-1",
            None,
            None,
            None,
        );

        let goal_pos = command.find("테스트 목표").unwrap_or(usize::MAX);
        let dod_pos = command.find("완료 기준 항목").unwrap_or(usize::MAX);
        assert!(goal_pos < dod_pos, "Goal should appear before DoD");
    }

    #[test]
    fn plan_context_block_injected_when_provided() {
        let command = build_auto_stage_command(
            &sample_task(),
            "WORK",
            &sample_agent("chief"),
            "governed",
            "policy-hash",
            ".agentCompany/work/work-abc/work/chief-1",
            None,
            Some("실행 계획 내용 여기"),
            None,
        );

        assert!(command.contains("[PLAN Stage Output"));
        assert!(command.contains("실행 계획 내용 여기"));
    }

    #[test]
    fn retry_context_block_injected_when_provided() {
        let command = build_auto_stage_command(
            &sample_task(),
            "WORK",
            &sample_agent("chief"),
            "governed",
            "policy-hash",
            ".agentCompany/work/work-abc/work/chief-1",
            None,
            None,
            Some("소스 변경 없음"),
        );

        assert!(command.contains("[재시도 컨텍스트"));
        assert!(command.contains("소스 변경 없음"));
    }
}
