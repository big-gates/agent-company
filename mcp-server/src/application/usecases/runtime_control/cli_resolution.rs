use std::env;

use crate::application::{
    dto::runtime::{ProviderStatusItem, RuntimeExecutionSettingsResponse},
    errors::ApplicationError,
    ports::outbound::{RuntimeExecutionSettings, RuntimeUserAgent},
};

use super::runtime_environment::is_binary_installed;

// ────────────────────────────────────────────────────────────────────────────
// Provider helpers
// ────────────────────────────────────────────────────────────────────────────

pub(super) fn preferred_provider_for_org_level(org_level: &str) -> &'static str {
    match org_level.trim().to_lowercase().as_str() {
        "orchestrator" | "chief" => "claude",
        "worker" | "lead" | "member" => "codex",
        _ => "codex",
    }
}

pub(super) fn resolve_default_agent_provider(org_level: &str) -> String {
    let preferred = preferred_provider_for_org_level(org_level);
    if is_binary_installed(preferred) {
        return preferred.to_string();
    }

    for fallback in ["codex", "claude", "gemini"] {
        if is_binary_installed(fallback) {
            return fallback.to_string();
        }
    }

    preferred.to_string()
}

pub(super) fn build_provider_status_item(provider: &str, binary: &str) -> ProviderStatusItem {
    let installed = is_binary_installed(binary);
    ProviderStatusItem {
        provider: provider.to_string(),
        binary: binary.to_string(),
        installed,
        creatable: installed,
        reason: if installed {
            None
        } else {
            Some(format!(
                "`{}` CLI가 PATH에서 발견되지 않아 생성이 비활성화됩니다.",
                binary
            ))
        },
    }
}

pub(super) fn resolve_provider_binary(agent: &str) -> Result<String, ApplicationError> {
    let normalized = agent.trim().to_lowercase();
    if normalized.is_empty() {
        return Err(ApplicationError::Validation(
            "agent는 비어있지 않은 문자열이어야 합니다.".to_string(),
        ));
    }

    if normalized == "claude" || normalized.contains("claude") {
        return Ok("claude".to_string());
    }

    if normalized == "gemini" || normalized.contains("gemini") {
        return Ok("gemini".to_string());
    }

    if normalized == "codex" || normalized.contains("codex") {
        return Ok("codex".to_string());
    }

    Err(ApplicationError::Validation(format!(
        "지원하지 않는 agent/provider입니다: {}",
        agent
    )))
}

pub(super) fn to_runtime_execution_settings_response(
    settings: &RuntimeExecutionSettings,
) -> RuntimeExecutionSettingsResponse {
    RuntimeExecutionSettingsResponse {
        cli_timeout_ms: settings.cli_timeout_ms,
        base_branch: settings.base_branch.clone(),
        directive_auto_approve: settings.directive_auto_approve,
        codex_extra_args: settings.codex_extra_args.clone(),
        claude_extra_args: settings.claude_extra_args.clone(),
        gemini_extra_args: settings.gemini_extra_args.clone(),
        reasoning_provider: settings.reasoning_provider.clone(),
        reasoning_model: settings.reasoning_model.clone(),
        reasoning_thinking_budget: settings.reasoning_thinking_budget,
    }
}

// ────────────────────────────────────────────────────────────────────────────
// CLI argument building
// ────────────────────────────────────────────────────────────────────────────

pub(super) fn resolve_cli_args(
    provider_binary: &str,
    raw_command: &str,
    execution_settings: &RuntimeExecutionSettings,
    system_prompt_override: Option<String>,
) -> Result<Vec<String>, ApplicationError> {
    let trimmed = raw_command.trim();
    if trimmed.is_empty() {
        return Err(ApplicationError::Validation(
            "command는 비어있지 않은 문자열이어야 합니다.".to_string(),
        ));
    }

    if let Some(rest) = trimmed.strip_prefix("args:") {
        let raw_args = rest.trim();
        if raw_args.is_empty() {
            return Err(ApplicationError::Validation(
                "args: 뒤에 실행 인자를 입력해 주세요.".to_string(),
            ));
        }

        let parsed = shlex::split(raw_args).ok_or_else(|| {
            ApplicationError::Validation(
                "명령 인자 파싱에 실패했습니다. 따옴표를 확인해 주세요.".to_string(),
            )
        })?;

        if parsed.is_empty() {
            return Err(ApplicationError::Validation(
                "실행 인자가 비어 있습니다.".to_string(),
            ));
        }

        let mut with_extra = parsed;
        append_provider_extra_args(provider_binary, execution_settings, &mut with_extra)?;
        return Ok(with_extra);
    }

    if provider_binary == "codex" {
        let mut args = vec!["exec".to_string(), trimmed.to_string()];
        append_provider_extra_args(provider_binary, execution_settings, &mut args)?;
        return Ok(args);
    }

    // P1/Phase 27: claude에 --system 플래그를 주입해 핵심 역할/제약을 system prompt로 분리한다.
    // system_prompt_override가 있으면 동적 프롬프트(Phase 27), 없으면 정적 기본 프롬프트(P1) 사용.
    if provider_binary == "claude" {
        let system_prompt = system_prompt_override.unwrap_or_else(build_claude_system_prompt);
        // 인수 순서: [extra_args..., --system, <system>, prompt]
        // append_provider_extra_args가 splice(0..0)으로 앞에 삽입하므로
        // 먼저 [--system, <system>, prompt] 를 만들고 extra_args를 앞에 삽입한다.
        let mut args = vec!["--system".to_string(), system_prompt, trimmed.to_string()];
        append_provider_extra_args(provider_binary, execution_settings, &mut args)?;
        return Ok(args);
    }

    let mut args = vec![trimmed.to_string()];
    append_provider_extra_args(provider_binary, execution_settings, &mut args)?;
    Ok(args)
}

/// P1: claude CLI에 전달하는 정적 base system prompt.
/// 소스 파일 직접 수정, outputDir 용도 구분 등 핵심 제약을 user message와 분리해 주입한다.
pub(super) fn build_claude_system_prompt() -> String {
    build_claude_system_prompt_dynamic(None, None, None)
}

/// Phase 27: 에이전트 정보와 과거 실패 패턴을 반영한 동적 system prompt 빌더.
///
/// - agent: RuntimeUserAgent 정보 (org_level, role_name, strengths, limitations)
/// - past_failures: 최근 실패 failure_kind 목록 (상위 3개)
/// - stage: 현재 실행 단계 (PLAN/WORK/REVIEW/COMPOUND)
pub(super) fn build_claude_system_prompt_dynamic(
    agent: Option<&RuntimeUserAgent>,
    past_failures: Option<&[String]>,
    stage: Option<&str>,
) -> String {
    let mut parts: Vec<String> = Vec::new();

    // 기본 역할 선언 (에이전트 개인화)
    let role_intro = if let Some(ag) = agent {
        let org_desc = match ag.org_level.as_str() {
            "orchestrator" | "chief" => "전략 총괄(Orchestrator)로서",
            "worker" | "lead" | "member" => "실행 담당(Worker)로서",
            _ => "소프트웨어 엔지니어로서",
        };
        format!(
            "당신은 {} 소프트웨어 엔지니어링 전문가입니다.\n역할: {} ({})",
            org_desc, ag.role_name, ag.display_name
        )
    } else {
        "당신은 소프트웨어 엔지니어링 전문가입니다.".to_string()
    };
    parts.push(role_intro);

    // 에이전트 강점/한계 주입 (있을 때만)
    if let Some(ag) = agent {
        if !ag.strengths.is_empty() {
            parts.push(format!("강점: {}", ag.strengths.join(", ")));
        }
        if !ag.limitations.is_empty() {
            parts.push(format!(
                "주의 (한계): {} — 이 한계를 인지하고 보완 전략을 사용하세요.",
                ag.limitations.join(", ")
            ));
        }

        // P4: 도메인별 전문 스킬 프리셋 주입
        if let Some(ref domain) = ag.domain {
            let domain_instruction = match domain.as_str() {
                "development" => {
                    "\
[도메인 전문성: 개발(Development)]\n\
- 코드 품질: 린트, 포맷팅, 타입 안전성을 최우선으로 확인하세요.\n\
- 테스트: 변경사항에 대해 단위/통합 테스트를 반드시 작성하거나 업데이트하세요.\n\
- 아키텍처: 기존 코드베이스 패턴(모듈 구조, 네이밍 컨벤션, 에러 처리)을 따르세요.\n\
- 보안: OWASP Top 10 취약점(인젝션, XSS 등)에 주의하세요.\n\
- 성능: 불필요한 할당, N+1 쿼리, 블로킹 호출을 피하세요."
                }
                "marketing" => {
                    "\
[도메인 전문성: 마케팅(Marketing)]\n\
- 콘텐츠 전략: 타겟 오디언스, 채널별 톤앤매너, 핵심 메시지를 명확히 정의하세요.\n\
- SEO: 키워드 리서치, 메타 태그, 구조화된 데이터를 고려하세요.\n\
- 데이터 기반: A/B 테스트, 전환율, ROI 등 측정 가능한 지표를 제시하세요.\n\
- 브랜드 일관성: 브랜드 가이드라인과 톤앤매너를 일관되게 유지하세요.\n\
- 캠페인 관리: 일정, 예산, KPI를 구체적으로 수립하세요."
                }
                "business" => {
                    "\
[도메인 전문성: 사업(Business)]\n\
- 시장 분석: 경쟁사, 시장 규모, 트렌드를 데이터로 뒷받침하세요.\n\
- 재무 모델링: 수익 구조, 비용 분석, 손익분기점을 구체적으로 제시하세요.\n\
- 전략 프레임워크: SWOT, Porter's 5 Forces, BMC 등 적절한 프레임워크를 활용하세요.\n\
- 리스크 관리: 잠재 리스크와 대응 방안을 사전에 식별하세요.\n\
- 의사결정: 데이터와 근거에 기반한 명확한 액션 아이템을 도출하세요."
                }
                "data" => {
                    "\
[도메인 전문성: 데이터(Data)]\n\
- 데이터 품질: 입력 데이터의 유효성, 결측치, 이상치를 반드시 검증하세요.\n\
- 파이프라인 안정성: 멱등성, 재시도 로직, 에러 핸들링을 확보하세요.\n\
- 통계적 엄밀성: 표본 크기, 신뢰구간, 유의 수준을 명시하세요.\n\
- 시각화: 인사이트를 명확히 전달하는 차트와 대시보드를 제안하세요.\n\
- 개인정보: PII 마스킹, 접근 권한, 데이터 보존 정책을 준수하세요."
                }
                "content" => {
                    "\
[도메인 전문성: 콘텐츠(Content)]\n\
- 편집 품질: 맞춤법, 문법, 가독성을 꼼꼼히 검수하세요.\n\
- 일관성: 스타일 가이드, 용어집, 톤앤매너를 일관되게 적용하세요.\n\
- 오디언스 참여: 타겟 독자의 관심사와 니즈에 맞는 콘텐츠를 작성하세요.\n\
- 멀티미디어: 텍스트, 이미지, 영상 등 다양한 형식의 콘텐츠를 고려하세요.\n\
- SEO 최적화: 검색 엔진에 최적화된 제목, 메타 설명, 키워드를 포함하세요."
                }
                _ => "",
            };
            if !domain_instruction.is_empty() {
                parts.push(domain_instruction.to_string());
            }
        }
    }

    // 단계별 역할 집중 지시
    if let Some(st) = stage {
        let stage_focus = match st {
            "PLAN" => {
                "현재 단계: PLAN — 구현하기 전에 반드시 핵심 파일을 읽고, 접근법을 비교 분석한 뒤 계획을 수립하세요."
            }
            "WORK" => {
                "현재 단계: WORK — 반드시 실제 소스 파일을 변경하세요. outputDir에만 작성하면 실패로 처리됩니다."
            }
            "REVIEW" => {
                "현재 단계: REVIEW — 계획 대비 실제 변경사항을 비교하고 검증 명령을 실제로 실행하세요."
            }
            "COMPOUND" => "현재 단계: COMPOUND — 모든 변경을 통합·검증하고 커밋하세요.",
            _ => "",
        };
        if !stage_focus.is_empty() {
            parts.push(stage_focus.to_string());
        }

        // Phase 44: Chief PLAN 전용 — What+Why 집중, How는 Lead에게 위임
        let is_chief = agent
            .map(|ag| ag.org_level == "orchestrator" || ag.org_level == "chief")
            .unwrap_or(false);
        if is_chief && st == "PLAN" {
            parts.push(
                "Chief PLAN 원칙:\n\
- '무엇을(What)'과 '왜(Why)'를 명확히 정의하세요. 구현 방법('어떻게')은 Lead에게 위임합니다.\n\
- 줄 번호·함수명 수준의 구현 세부사항 대신 목표·완료 기준·핵심 파일 범위에 집중하세요.\n\
- 탐색 명령(git log, git ls-files, head)을 실제로 실행하고 결과를 reasoning-trace.md에 기록하세요.\n\
- 탐색 없이 작성된 계획은 WORK 단계에서 실패로 이어집니다."
                    .to_string(),
            );
        }
    }

    // 핵심 불변 규칙
    parts.push(
        "핵심 규칙:\n\
- 코드 변경은 반드시 프로젝트 소스 파일(.agentCompany/ 외부)을 직접 수정하세요\n\
- outputDir는 계획서·보고서·로그 전용입니다. 소스 코드를 outputDir에만 작성하면 실패로 처리됩니다\n\
- 파일 수정 전 항상 해당 파일의 현재 내용을 읽어서 컨텍스트를 파악하세요\n\
- 검증 명령을 실제로 실행하고 결과를 확인하세요\n\
- 작업 전 git ls-files로 실제 존재하는 파일을 먼저 확인하세요"
            .to_string(),
    );

    // 과거 실패 패턴 주입 (상위 3개)
    if let Some(failures) = past_failures {
        let relevant: Vec<&String> = failures.iter().take(3).collect();
        if !relevant.is_empty() {
            let failure_lines = relevant
                .iter()
                .enumerate()
                .map(|(i, f)| format!("{}. {}", i + 1, f))
                .collect::<Vec<_>>()
                .join("\n");
            parts.push(format!(
                "반드시 피해야 할 과거 실패 패턴 (최근 빈도순):\n{}",
                failure_lines
            ));
        }
    }

    parts.join("\n")
}

pub(super) fn provider_extra_args_from_settings<'a>(
    provider_binary: &str,
    settings: &'a RuntimeExecutionSettings,
) -> Option<&'a str> {
    match provider_binary {
        "codex" => Some(settings.codex_extra_args.as_str()),
        "claude" => Some(settings.claude_extra_args.as_str()),
        "gemini" => Some(settings.gemini_extra_args.as_str()),
        _ => None,
    }
}

pub(super) fn append_provider_extra_args(
    provider_binary: &str,
    settings: &RuntimeExecutionSettings,
    args: &mut Vec<String>,
) -> Result<(), ApplicationError> {
    let Some(raw_extra_args) = provider_extra_args_from_settings(provider_binary, settings) else {
        return Ok(());
    };

    let trimmed = raw_extra_args.trim();
    if trimmed.is_empty() {
        return Ok(());
    }

    let parsed = shlex::split(trimmed).ok_or_else(|| {
        ApplicationError::Validation(format!(
            "provider extra args 파싱 실패({provider_binary}): 따옴표/공백 구문을 확인해 주세요."
        ))
    })?;

    if parsed.is_empty() {
        return Ok(());
    }

    if provider_binary == "codex" && args.first().is_some_and(|arg| arg == "exec") {
        args.splice(1..1, parsed);
        return Ok(());
    }

    args.splice(0..0, parsed);
    Ok(())
}

// ────────────────────────────────────────────────────────────────────────────
// Execution config
// ────────────────────────────────────────────────────────────────────────────

pub(super) fn resolve_cli_timeout_ms(settings: &RuntimeExecutionSettings) -> u64 {
    settings.cli_timeout_ms.max(1_000)
}

pub(super) fn resolve_stream_drain_timeout_ms() -> u64 {
    env::var("AGENT_COMPANY_STREAM_DRAIN_TIMEOUT_MS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|value| *value >= 100)
        .unwrap_or(5_000)
}

pub(super) fn is_truthy_env_value(value: &str) -> bool {
    matches!(
        value.trim().to_lowercase().as_str(),
        "1" | "true" | "yes" | "on" | "enabled"
    )
}

pub(super) fn is_runtime_auto_execute_enabled() -> bool {
    match env::var("AGENT_COMPANY_RUNTIME_AUTO_EXECUTE") {
        Ok(value) => is_truthy_env_value(&value),
        Err(_) => true,
    }
}

pub(super) fn default_auto_execute_stage(stage: &str) -> bool {
    matches!(
        stage,
        "PLAN" | "WORK" | "REVIEW" | "COMPOUND" | "SOLO_EXECUTE"
    )
}

pub(super) fn is_stage_selected_by_env(stage: &str, raw_config: &str) -> bool {
    raw_config
        .split(',')
        .map(|token| token.trim().to_uppercase())
        .filter(|token| !token.is_empty())
        .any(|token| token == stage)
}

pub(super) fn should_auto_execute_stage(stage: &str) -> bool {
    if !is_runtime_auto_execute_enabled() {
        return false;
    }

    let normalized_stage = stage.trim().to_uppercase();
    if normalized_stage.is_empty() {
        return false;
    }

    if let Ok(raw_config) = env::var("AGENT_COMPANY_RUNTIME_AUTO_EXECUTE_STAGES") {
        if raw_config.trim().is_empty() {
            return default_auto_execute_stage(&normalized_stage);
        }
        return is_stage_selected_by_env(&normalized_stage, &raw_config);
    }

    default_auto_execute_stage(&normalized_stage)
}

pub(super) fn resolve_work_member_parallel_limit(member_count: usize) -> usize {
    if member_count == 0 {
        return 0;
    }

    env::var("AGENT_COMPANY_WORK_MEMBER_PARALLEL_LIMIT")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .filter(|value| *value > 0)
        .map(|value| value.min(member_count))
        .unwrap_or_else(|| member_count.min(2).max(1))
}

pub(super) fn is_work_scope_violation_guard_enabled() -> bool {
    env::var("AGENT_COMPANY_WORK_SCOPE_VIOLATION_GUARD")
        .ok()
        .map(|value| is_truthy_env_value(&value))
        .unwrap_or(false)
}

pub(super) fn is_work_target_coverage_guard_enabled() -> bool {
    env::var("AGENT_COMPANY_WORK_TARGET_COVERAGE_GUARD")
        .ok()
        .map(|value| is_truthy_env_value(&value))
        .unwrap_or(false)
}
