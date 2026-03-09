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
    code_excerpt: Option<&str>,
    plan_context: Option<&str>,
    retry_context: Option<&str>,
    project_context: Option<&str>,
    context_diagnostics: Option<&str>,
    past_insights: Option<&str>,
    directive_history: Option<&str>,
    failure_hints: Option<&str>,    // param 15 — WORK 전용 과거 실패 경보
    review_checklist: Option<&str>, // param 16 — REVIEW 전용 체크리스트
    learned_verifications: Option<&str>, // param 17 — PLAN 전용 학습된 검증 명령어
    cross_directive: Option<&str>,  // param 18 — PLAN 전용 유사 directive 과거 교훈
    workstream_template: Option<&str>, // param 19 — PLAN 복잡도 기반 워크스트림 구조 힌트 (Phase 36)
    diff_stat: Option<&str>,           // param 20 — REVIEW diff stat 전용 블록 (Phase 37)
    agentic_plan_ctx: Option<&str>,    // param 21 — Chief PLAN agentic context (Phase 46)
    snapshot_context: Option<&str>,    // param 22 — Phase 58 WORK 이전 실행 스냅샷 (WORK 전용)
    reasoning_pre_pass: Option<&str>, // param 23 — Phase R1 사전 추론 분석 (PLAN/SOLO_EXECUTE 전용)
    uncertainty_warning: Option<&str>, // param 24 — Phase R5 불확실성 경고 (WORK/SOLO_EXECUTE 전용)
    evo_modifiers: Option<&str>,      // param 25 — Layer 4 프롬프트 진화 genome modifier (전 단계)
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
    let code_context_block = code_excerpt
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.to_string())
        .unwrap_or_else(|| "관련 코드 컨텍스트 없음".to_string());

    // 프로젝트 구조 컨텍스트 블록 (init 시 분석된 결과)
    let project_context_block = project_context
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| format!("\n{value}\n"))
        .unwrap_or_default();
    let context_diagnostics_block = context_diagnostics
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| {
            format!(
                "Context Load Diagnostics (fallback applied):\n{}\n\n",
                value
            )
        })
        .unwrap_or_default();

    let work_role_instruction = build_work_role_instruction(stage, agent, task);
    let cycle_end_commit_instruction = build_cycle_end_commit_instruction(stage);
    let work_role_instruction_block = if work_role_instruction.is_empty() {
        String::new()
    } else {
        format!("\nWORK 역할 지침:\n{}\n", work_role_instruction)
    };

    // P0-B: PLAN 컨텍스트를 최상단에 배치 (WORK/REVIEW에서 에이전트가 가장 먼저 읽도록)
    let plan_context_block = plan_context
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| {
            format!(
                "[PLAN Stage Output — 반드시 이 계획의 파일 경로를 기반으로 작업하세요]\n{}\n\n",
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

    // Directive history block — PLAN/SOLO_EXECUTE 단계, 같은 directive 과거 실행 이력 (Phase 6)
    let directive_history_block = if stage == "PLAN" || stage == "SOLO_EXECUTE" {
        directive_history
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| {
                format!(
                    "\n[지시 실행 이력 — 같은 지시의 과거 시도, 반드시 참고하세요]\n{}\n",
                    value
                )
            })
            .unwrap_or_default()
    } else {
        String::new()
    };

    // Past insights block — PLAN/SOLO_EXECUTE 단계에서 주입 (RAG 인덱싱 지연 우회)
    let past_insights_block = if stage == "PLAN" || stage == "SOLO_EXECUTE" {
        past_insights
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| {
                format!(
                    "\n[이전 사이클 교훈 — PLAN 시 반드시 참고하세요]\n{}\n",
                    value
                )
            })
            .unwrap_or_default()
    } else {
        String::new()
    };

    // Failure hints block — WORK/SOLO_EXECUTE 단계에서 주입 (같은 directive 과거 실패 경보)
    let failure_hints_block = if stage == "WORK" || stage == "SOLO_EXECUTE" {
        failure_hints
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| {
                format!(
                    "\n[과거 실패 패턴 — 반드시 회피하세요]\n{}\n위 실패 유형을 반복하지 마세요.\n",
                    value
                )
            })
            .unwrap_or_default()
    } else {
        String::new()
    };

    // Review checklist block — REVIEW 단계에서만 주입 (과거 실패 패턴 기반 체크리스트)
    let review_checklist_block = if stage == "REVIEW" {
        review_checklist
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| {
                format!(
                    "\n[리뷰 집중 항목 — 이 directive의 과거 실패 패턴 기반, 반드시 확인하세요]\n{}\n",
                    value
                )
            })
            .unwrap_or_default()
    } else {
        String::new()
    };

    // Cross-directive block — PLAN/SOLO_EXECUTE 단계에서 주입 (Phase 15)
    let cross_directive_block = if stage == "PLAN" || stage == "SOLO_EXECUTE" {
        cross_directive
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| {
                format!(
                    "\n[유사 지시 교훈 — 비슷한 과거 지시의 성공/실패 패턴, PLAN 시 참고하세요]\n{}\n",
                    value
                )
            })
            .unwrap_or_default()
    } else {
        String::new()
    };

    // Learned verifications block — PLAN/SOLO_EXECUTE 단계에서 주입 (Phase 14)
    let learned_verifications_block = if stage == "PLAN" || stage == "SOLO_EXECUTE" {
        learned_verifications
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(|value| {
                format!(
                    "\n[학습된 검증 명령어 — 이전 성공 사이클에서 효과적이었던 명령어, PLAN 시 반드시 포함하세요]\n{}\n",
                    value
                )
            })
            .unwrap_or_default()
    } else {
        String::new()
    };

    // Phase 36: PLAN 복잡도 기반 워크스트림 구조 힌트 블록
    let workstream_template_block = if stage == "PLAN" {
        workstream_template
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(|v| {
                format!(
                    "\n[워크스트림 복잡도 힌트 (Phase 36) — 아래 구조를 참고해 Workstream 표를 작성하세요]\n{}\n",
                    v
                )
            })
            .unwrap_or_default()
    } else {
        String::new()
    };

    // Phase 37: REVIEW diff stat 전용 블록
    let diff_stat_block = if stage == "REVIEW" {
        diff_stat
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(|v| {
                format!(
                    "\n[변경 파일 통계 (Phase 37) — 이번 사이클에서 수정된 파일 규모]\n{}\n",
                    v
                )
            })
            .unwrap_or_default()
    } else {
        String::new()
    };

    // Phase 46: Chief PLAN/SOLO_EXECUTE agentic context boost (git log + 과거 플랜 패턴)
    let agentic_plan_ctx_block = if stage == "PLAN" || stage == "SOLO_EXECUTE" {
        agentic_plan_ctx
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(|v| format!("\n{}\n", v))
            .unwrap_or_default()
    } else {
        String::new()
    };

    // Phase R1: PLAN/SOLO_EXECUTE 사전 추론 분석 블록
    let reasoning_pre_pass_block = if stage == "PLAN" || stage == "SOLO_EXECUTE" {
        reasoning_pre_pass
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(|v| {
                format!(
                    "\n[사전 추론 분석 — 이 분석을 기반으로 PLAN을 작성하세요]\n{}\n",
                    v
                )
            })
            .unwrap_or_default()
    } else {
        String::new()
    };

    // Phase R5: WORK/SOLO_EXECUTE 불확실성 경고 블록
    let uncertainty_warning_block = if stage == "WORK" || stage == "SOLO_EXECUTE" {
        uncertainty_warning
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(|v| format!("\n{}\n", v))
            .unwrap_or_default()
    } else {
        String::new()
    };

    // Phase 58: WORK/SOLO_EXECUTE 이전 실행 스냅샷 블록 (재시도 컨텍스트 보강)
    let snapshot_context_block = if stage == "WORK" || stage == "SOLO_EXECUTE" {
        snapshot_context
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(|v| format!("\n{}\n", v))
            .unwrap_or_default()
    } else {
        String::new()
    };

    // Layer 4: 프롬프트 진화 genome modifiers 블록
    let evo_modifiers_block = evo_modifiers
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(|v| format!("\n[프롬프트 최적화 지침]\n{}\n", v))
        .unwrap_or_default();

    // P0-A + P0-B: stage별 맞춤 지시 (PLAN은 git ls-files 기반 파일 탐색 강제)
    let stage_instructions =
        build_stage_instructions(task, stage, output_dir, cycle_end_commit_instruction);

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
{plan_context_block}\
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
{retry_context_block}\
{directive_history_block}\
{past_insights_block}\
{agentic_plan_ctx_block}\
{reasoning_pre_pass_block}\
{cross_directive_block}\
{workstream_template_block}\
{failure_hints_block}\
{uncertainty_warning_block}\
{review_checklist_block}\
{learned_verifications_block}\
{snapshot_context_block}\
\n\
[참고 컨텍스트]{project_context_block}\
{diff_stat_block}\
{context_diagnostics_block}\
RAG Context Excerpt (role/stage):\n\
{rag_context_block}\n\
\n\
Repository Code Context (target-files):\n\
{code_context_block}\n\
{work_role_instruction_block}\
{evo_modifiers_block}\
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
{stage_instructions}",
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
        code_context_block = code_context_block,
        collaboration_instruction = collaboration_instruction,
        required_outputs = required_outputs,
        reporting_hint = reporting_hint,
        work_role_instruction_block = work_role_instruction_block,
        plan_context_block = plan_context_block,
        retry_context_block = retry_context_block,
        directive_history_block = directive_history_block,
        past_insights_block = past_insights_block,
        failure_hints_block = failure_hints_block,
        uncertainty_warning_block = uncertainty_warning_block,
        review_checklist_block = review_checklist_block,
        learned_verifications_block = learned_verifications_block,
        cross_directive_block = cross_directive_block,
        workstream_template_block = workstream_template_block,
        diff_stat_block = diff_stat_block,
        agentic_plan_ctx_block = agentic_plan_ctx_block,
        reasoning_pre_pass_block = reasoning_pre_pass_block,
        stage_instructions = stage_instructions,
        project_context_block = project_context_block,
        context_diagnostics_block = context_diagnostics_block,
        snapshot_context_block = snapshot_context_block,
        evo_modifiers_block = evo_modifiers_block,
    )
}

/// P0-A: stage별 맞춤 지시를 반환한다.
/// - PLAN: git ls-files 기반 파일 탐색 후 execution-plan.md 작성 강제
/// - WORK: 명시된 실행 계약이 있으면 소스 변경/검증을 강하게 요구
/// - COMPOUND: 통합 + 커밋 포함
/// - 나머지 (REVIEW 등): 범용 지시
fn build_stage_instructions(
    task: &WorkTask,
    stage: &str,
    output_dir: &str,
    cycle_end_commit_instruction: &str,
) -> String {
    let has_explicit_execution_contract =
        !task.target_files.is_empty() || !task.verification_commands.is_empty();
    match stage {
        "PLAN" => format!(
            "0) [탐색 단계 — 계획 작성 전 필수, 아래 명령을 실제로 실행하세요]\n\
   소스 파일 수정 금지. 탐색 명령 실행 → 결과 기록 → 계획 수립 순서를 반드시 따르세요.\n\
   0a) 최근 변경 흐름 파악:\n\
       `git log --oneline -15`\n\
       → 최근 어떤 작업이 이루어졌는지 파악하세요.\n\
   0b) 작업 관련 파일 탐색:\n\
       `git ls-files | grep -E '\\.(rs|tsx?|ts|py|json|toml|yaml|yml|md|css)$'`\n\
       → 실제 존재하는 파일 목록을 확인하세요. 존재하지 않는 경로를 계획에 쓰면 WORK가 실패합니다.\n\
   0c) 핵심 파일 직접 읽기 (2~4개):\n\
       작업 관련 파일을 `head -n 80 <파일경로>` 로 읽고 현재 구조를 파악하세요.\n\
       읽은 파일과 발견한 패턴을 reasoning-trace.md에 기록하세요.\n\
   0d) 접근법 비교 (2~3가지): 각 접근법의 장단점을 비교하고 최선을 선택하세요.\n\
   0e) 위험 예상: 이 변경으로 깨질 수 있는 동작 2~3가지와 완화 방법을 기술하세요.\n\
   위 탐색 결과를 `reasoning-trace.md`로 outputDir({output_dir})에 저장하세요. 필수 섹션:\n\
   ## 목표 요약\n\
   (1~2문장)\n\
   ## 탐색한 파일 (실행 증거)\n\
   - `실제/경로/파일.확장자` — 발견한 패턴/현재 구조\n\
   ## 접근법 비교\n\
   | 접근법 | 장점 | 단점 |\n\
   |---|---|---|\n\
   | A | ... | ... |\n\
   ## 선택한 접근법\n\
   (선택 이유와 근거)\n\
   ## 예상 리스크\n\
   - 리스크 1: (완화 방법)\n\
1) `execution-plan.md`와 `reasoning-trace.md`를 outputDir({output_dir})에 반드시 작성하세요.\n\
   execution-plan.md 필수 형식 (마크다운 + YAML 블록 모두 포함):\n\
   ## 수정 파일 목록\n\
   - `실제/경로/파일.확장자` — 변경 이유 (1줄)\n\
   ## 검증 명령\n\
   - `실행 가능한 검증 명령`\n\
   ## Workstream\n\
   작업이 독립적인 두 영역으로 분리 가능하면 아래 표를 포함하세요 (단일 영역이면 생략 가능):\n\
   | Workstream | Owner | 파일 범위 |\n\
   |---|---|---|\n\
   | WS-1 [영역명] | `[역할]-member` | [실제 디렉토리 경로]/ |\n\
   | WS-2 [영역명] | `[역할]-member` | [실제 디렉토리 경로]/ |\n\
   ## Structured Plan (기계 파싱용 — 반드시 포함)\n\
   ```yaml\n\
   target_files:\n\
     - \"실제/경로/파일.확장자\"\n\
   verification:\n\
     - \"cargo check -p mcp-server\"\n\
   workstreams:\n\
     - id: \"WS-1\"\n\
       owner: \"backend-member\"\n\
       files: [\"mcp-server/src/\"]\n\
   ```\n\
   Owner는 소문자 kebab-case role 이름이어야 하며 0b에서 확인한 실제 경로를 기반으로 작성하세요.\n\
2) PLAN 단계에서 소스 파일을 수정하면 안 됩니다. 산출물은 outputDir에만 저장하세요.\n\
3) 탐색 없이 계획만 작성하면 실패로 처리됩니다. reasoning-trace.md에 탐색 증거를 반드시 남기세요.\n\
4) Chief는 '무엇을(What)'과 '왜(Why)'에 집중하세요. 구현 세부사항('어떻게')은 Lead에게 위임합니다.\n\
4-a) 작업 범위가 크거나(targetFiles >= 5 또는 DoD >= 4) 두 단계로 나눌 수 있으면 `phase-plan.md`를 추가 작성하세요:\n\
   1단계: 현재 실행할 핵심 구현\n\
   2단계: 이번 완료 후 자동 제안될 후속 지시\n\
5) 마지막 응답은 반드시 아래 형식으로 작성하세요.\n\
- 탐색 요약 (읽은 파일, 발견한 패턴)\n\
- 선택한 접근법과 근거\n\
- 수정 예정 파일 목록(탐색으로 확인된 실제 경로)\n
- 검증 계획\n\
- Workstream 표 (분리 가능한 경우)\n\
- 예상 리스크",
            output_dir = output_dir,
        ),
        "WORK" => format!(
            "1) 현재 workdir에서 제목과 DoD를 충족하는 결과를 만드세요. 명시된 targetFiles가 있으면 해당 소스 파일을 우선 수정/생성하세요.\n\
2) 필요한 검증 또는 확인 절차를 수행하고 실패 시 원인을 수정/보완하세요.\n\
3) 산출물 문서(계획서·리뷰 보고서·로그 등)는 outputDir({output_dir})에 저장하세요.\n\
{cycle_end_commit}\
4) 금지: git branch/worktree 조작(switch/checkout -b/worktree/rebase/cherry-pick) / \
.agentCompany 상태파일 직접수정 / 루트 템플릿 경로(knowledge-base/, rag-agent-core/) 변경\n\
5) WORK 완료 근거: {work_completion_rule}\n\
6) 마지막 응답은 반드시 아래 형식으로 작성하세요.\n\
- 변경 요약\n\
- 변경 파일 목록(파일 경로 명시 필수)\n\
- 실행/검증 명령과 결과(성공/실패 포함)\n\
- 남은 리스크",
            output_dir = output_dir,
            cycle_end_commit = cycle_end_commit_instruction,
            work_completion_rule = if has_explicit_execution_contract {
                "프로젝트 소스 파일(.agentCompany/ 밖) 1개 이상 변경 필수(artifact-only 금지)"
            } else {
                "작업 성격에 맞는 결과물과 확인 근거를 남길 것(코드 변경이 필수는 아님)"
            },
        ),
        "COMPOUND" => format!(
            "1) 모든 에이전트의 WORK 결과를 검토·통합하고 최종 검증을 수행하세요.\n\
2) 충돌하는 변경이 있으면 해소하고 최종 상태를 확정하세요.\n\
3) 산출물 문서는 outputDir({output_dir})에 저장하세요.\n\
{cycle_end_commit}\
4) 금지: git branch/worktree 조작 / .agentCompany 상태파일 직접수정 / 루트 템플릿 경로 변경\n\
5) 마지막 응답은 반드시 아래 형식으로 작성하세요.\n\
- 통합 요약\n\
- 최종 변경 파일 목록\n\
- 검증 명령과 결과\n\
- 커밋 해시\n\
- 남은 리스크",
            output_dir = output_dir,
            cycle_end_commit = cycle_end_commit_instruction,
        ),
        "SOLO_EXECUTE" => format!(
            "## Solo Mode — 단일 실행으로 분석→구현→검증→커밋을 모두 완료하세요.\n\
이 작업은 낮은 복잡도로 평가되어 Solo 모드로 실행됩니다. 하나의 실행에서 모든 단계를 수행하세요.\n\
\n\
### 1단계: 분석 (PLAN에 해당)\n\
1) `git log --oneline -10` 으로 최근 변경 흐름을 파악하세요.\n\
2) `git ls-files | grep -E '\\.(rs|tsx?|ts|py|json|toml|yaml|yml|md|css)$'` 로 파일 목록을 확인하세요.\n\
3) 작업 관련 핵심 파일 1~3개를 `head -n 80 <파일경로>`로 읽고 현재 구조를 파악하세요.\n\
\n\
### 2단계: 구현 (WORK에 해당)\n\
4) 현재 workdir에서 제목과 DoD를 충족하는 결과를 만드세요. 명시된 targetFiles가 있으면 해당 소스 파일을 우선 수정/생성하세요.\n\
5) {solo_completion_rule}\n\
\n\
### 3단계: 검증 (REVIEW에 해당)\n\
6) verification_commands가 있으면 실제로 실행하고, 없으면 적절한 확인 절차를 직접 선정하세요.\n\
7) 변경이 기존 동작을 깨뜨리지 않는지 확인하세요.\n\
\n\
### 4단계: 커밋 및 보고\n\
8) 수정한 파일만 스테이징하여 커밋하고, 커밋 해시를 보고에 포함하세요.\n\
9) outputDir({output_dir})에 `solo-report.md`를 저장하세요. 필수 포함:\n\
   ## 변경 요약\n\
   ## 변경 파일 목록\n\
   ## 검증 결과\n\
   ## 커밋 해시\n\
10) 금지: git branch/worktree 조작 / .agentCompany 상태파일 직접수정 / 루트 템플릿 경로 변경\n\
11) 마지막 응답은 반드시 아래 형식으로 작성하세요.\n\
- 변경 요약 (1~2문장)\n\
- 변경 파일 목록\n\
- 검증 명령과 결과\n\
- 커밋 해시\n\
- 남은 리스크",
            output_dir = output_dir,
            solo_completion_rule = if has_explicit_execution_contract {
                "프로젝트 소스 파일(.agentCompany/ 밖) 1개 이상 변경 필수 (artifact-only 금지)."
            } else {
                "작업 성격에 맞는 결과물과 확인 근거를 남기세요. 코드 변경은 필수가 아닙니다."
            },
        ),
        "REVIEW" => format!(
            "1) `git diff HEAD -- '*.rs' '*.ts' '*.tsx' '*.py' '*.go'` 로 실제 변경된 파일과 내용을 확인하세요.\n\
2) outputDir 하위 execution-plan.md(계획)와 실제 변경사항을 비교하세요:\n\
   - 계획에 있었지만 미구현된 항목을 열거하세요.\n\
   - 계획에 없었는데 추가된 변경을 열거하세요.\n\
3) verification_commands를 **실제로 실행**하고 각 명령의 결과(성공/실패/출력 요약)를 기록하세요.\n\
4) [적대적 리뷰] 이 변경으로 깨질 수 있는 시나리오 2~3가지를 구체적으로 기술하세요.\n\
5) 미해결 항목을 High/Medium/Low 리스크로 분류해 outputDir({output_dir})에 `review-report.md`로 저장하세요.\n\
   review-report.md 필수 포함 항목:\n\
   ## 계획 대비 달성도\n\
   | 계획 항목 | 달성 여부 | 비고 |\n\
   |---|---|---|\n\
   ## 검증 명령 결과\n\
   | 명령 | 결과 | 출력 요약 |\n\
   |---|---|---|\n\
   ## 리스크 목록\n\
   | 리스크 | 등급(H/M/L) | 완화 방법 |\n\
   |---|---|---|\n\
6) 금지: git branch/worktree 조작 / .agentCompany 상태파일 직접수정 / 루트 템플릿 경로 변경\n\
7) 마지막 응답은 반드시 아래 형식으로 작성하세요.\n\
- 리뷰 요약 (계획 대비 실제 달성도 %%)\n\
- 검증 명령 결과 (각 명령별 성공/실패)\n\
- 미해결 리스크 목록 (H/M/L 분류)\n\
- 추가 작업(ADDITIONAL_WORK) 필요 여부 판단",
            output_dir = output_dir,
        ),
        _ => format!(
            // ADDITIONAL_WORK 등
            "1) 현재 workdir에서 제목과 DoD에 따라 작업을 수행하세요.\n\
2) 필요한 검증 명령을 실행하세요.\n\
3) 산출물 문서는 outputDir({output_dir})에 저장하세요.\n\
4) 금지: git branch/worktree 조작 / .agentCompany 상태파일 직접수정 / 루트 템플릿 경로 변경\n\
5) 마지막 응답은 반드시 아래 형식으로 작성하세요.\n\
- 작업 요약\n\
- 처리 파일 목록\n\
- 검증 명령과 결과\n\
- 남은 리스크",
            output_dir = output_dir,
        ),
    }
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
- outputDir에 `work-breakdown.md`, `member-handoff.md`, `verification-plan.md` 3개를 우선 작성하고 **아래 고정 포맷을 그대로 준수**하세요.\n\
- `work-breakdown.md` 필수 포맷:\n\
  ---\n\
  schemaVersion: \"1.0\"\n\
  artifactType: \"work-breakdown\"\n\
  ---\n\
  # Work Breakdown\n\
  ## Scope Matrix\n\
  | Role | Target Files | Task | DoD |\n\
  |---|---|---|---|\n\
  | `<role-name>` | `path/a`, `path/b` | 구현 내용 1문장 | 검증 가능한 완료 조건 |\n\
  ## File Lock Strategy\n\
  - 잠금 순서와 충돌 회피 규칙\n\
- `member-handoff.md` 필수 포맷:\n\
  ---\n\
  schemaVersion: \"1.0\"\n\
  artifactType: \"member-handoff\"\n\
  ---\n\
  # Member Handoff\n\
  ## Delegation Matrix\n\
  | To(Role) | Input Files | Change Instructions | Verification |\n\
  |---|---|---|---|\n\
  | `<role-name>` | `path/a` | 수정 지시 1~2문장 | 실행할 명령 |\n\
  ## Escalation Rules\n\
  - 충돌/블로커 발생 시 보고 경로\n\
- `verification-plan.md` 필수 포맷:\n\
  ---\n\
  schemaVersion: \"1.0\"\n\
  artifactType: \"verification-plan\"\n\
  ---\n\
  # Verification Plan\n\
  ## Command Matrix\n\
  | Command | Scope | Expected Signal | Owner |\n\
  |---|---|---|---|\n\
  | `cargo test --quiet` | `mcp-server/...` | `exit=0` | `<role-name>` |\n\
  ## Failure Handling\n\
  - 실패 시 재현 절차와 수정 우선순위",
                plan_dir = plan_dir,
            )
        }
        "worker" | "member" => {
            let plan_base = format!(".agentCompany/work/{work_id}/plan", work_id = task.work_id);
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
- [추론 컨텍스트] chief의 추론 과정을 참고해 작업 의도를 파악하세요:\n\
  경로: `{plan_base}/*/reasoning-trace.md` (있을 경우)\n\
  이 파일에 선택한 접근법과 근거가 기록되어 있습니다. 같은 방향으로 구현하세요.\n\
- lead의 계획된 담당 범위만 수행하고, 다른 멤버 범위를 임의 수정하지 마세요.\n\
- 충돌 가능 파일을 발견하면 즉시 lead에게 재배정을 요청하고 근거를 남기세요.\n\
- 본인 담당 범위의 검증 로그를 outputDir에 분리 기록하세요.",
                lead_breakdown_hint,
                plan_base = plan_base,
            )
        }
        _ => String::new(),
    }
}

fn build_cycle_end_commit_instruction(stage: &str) -> &'static str {
    if stage == "COMPOUND" || stage == "SOLO_EXECUTE" {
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
            work_execution_mode: None,
            assignee: "chief-1".to_string(),
            status: "working".to_string(),
            directive_id: None,
            risk_level: None,
            due_by: None,
            execution_mode: None,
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
            model_override: None,
            domain: None,
        }
    }

    #[test]
    fn work_lead_instruction_is_delegation_first() {
        let command = build_auto_stage_command(
            &sample_task(),
            "WORK",
            &sample_agent("lead"),
            "adaptive",
            "policy-hash",
            ".agentCompany/work/work-abc/work/lead-1",
            Some("Lead는 work-breakdown 기반으로 멤버 위임을 우선한다."),
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None, // param 19 — workstream_template
            None, // param 20 — diff_stat
            None, // param 21 — agentic_plan_ctx
            None, // param 22 — snapshot_context (Phase 58)
            None, // param 23 — reasoning_pre_pass (Phase R1)
            None, // param 24 — uncertainty_warning (Phase R5)
            None, // param 25 — evo_modifiers (Layer 4)
        );

        assert!(command.contains("lead의 1차 임무는 분해/위임/검증 계획 수립입니다."));
        assert!(command.contains("직접 코드 수정은 기본적으로 지양"));
        assert!(command.contains("work-breakdown.md"));
        assert!(command.contains("member-handoff.md"));
        assert!(command.contains("# Work Breakdown"));
        assert!(command.contains("## Delegation Matrix"));
        assert!(command.contains("# Verification Plan"));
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
            &sample_agent("orchestrator"),
            "adaptive",
            "policy-hash",
            ".agentCompany/work/work-abc/work/chief-1",
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None, // param 19 — workstream_template
            None, // param 20 — diff_stat
            None, // param 21 — agentic_plan_ctx
            None, // param 22 — snapshot_context (Phase 58)
            None, // param 23 — reasoning_pre_pass (Phase R1)
            None, // param 24 — uncertainty_warning (Phase R5)
            None, // param 25 — evo_modifiers (Layer 4)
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
            &sample_agent("orchestrator"),
            "adaptive",
            "policy-hash",
            ".agentCompany/work/work-abc/work/chief-1",
            None,
            None,
            Some("실행 계획 내용 여기"),
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None, // param 19 — workstream_template
            None, // param 20 — diff_stat
            None, // param 21 — agentic_plan_ctx
            None, // param 22 — snapshot_context (Phase 58)
            None, // param 23 — reasoning_pre_pass (Phase R1)
            None, // param 24 — uncertainty_warning (Phase R5)
            None, // param 25 — evo_modifiers (Layer 4)
        );

        assert!(command.contains("[PLAN Stage Output"));
        assert!(command.contains("실행 계획 내용 여기"));
    }

    #[test]
    fn retry_context_block_injected_when_provided() {
        let command = build_auto_stage_command(
            &sample_task(),
            "WORK",
            &sample_agent("orchestrator"),
            "adaptive",
            "policy-hash",
            ".agentCompany/work/work-abc/work/chief-1",
            None,
            None,
            None,
            Some("소스 변경 없음"),
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None, // param 19 — workstream_template
            None, // param 20 — diff_stat
            None, // param 21 — agentic_plan_ctx
            None, // param 22 — snapshot_context (Phase 58)
            None, // param 23 — reasoning_pre_pass (Phase R1)
            None, // param 24 — uncertainty_warning (Phase R5)
            None, // param 25 — evo_modifiers (Layer 4)
        );

        assert!(command.contains("[재시도 컨텍스트"));
        assert!(command.contains("소스 변경 없음"));
    }

    #[test]
    fn code_context_block_injected_when_provided() {
        let command = build_auto_stage_command(
            &sample_task(),
            "WORK",
            &sample_agent("orchestrator"),
            "adaptive",
            "policy-hash",
            ".agentCompany/work/work-abc/work/chief-1",
            None,
            Some("### mcp-server/src/main.rs\n1: fn main() {}"),
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None,
            None, // param 19 — workstream_template
            None, // param 20 — diff_stat
            None, // param 21 — agentic_plan_ctx
            None, // param 22 — snapshot_context (Phase 58)
            None, // param 23 — reasoning_pre_pass (Phase R1)
            None, // param 24 — uncertainty_warning (Phase R5)
            None, // param 25 — evo_modifiers (Layer 4)
        );

        assert!(command.contains("Repository Code Context"));
        assert!(command.contains("mcp-server/src/main.rs"));
    }
}
