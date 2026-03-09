use std::{
    collections::{HashMap, HashSet, VecDeque},
    env,
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::{
    fs,
    process::Command,
    sync::{Mutex, Notify, RwLock, broadcast, oneshot},
    task::JoinHandle,
};
use tracing::{error, info, warn};

mod agent_docs;
mod approval;
mod archive;
mod auto_stage_executor;
mod bounded_contexts;
mod cli_resolution;
mod command_execution;
mod cycle_reporting;
mod directive_parser;
mod directive_routing;
mod experience_store;
mod failure_detection;
mod follow_up;
mod git_worktree;
mod knowledge_manifest;
mod member_score_policy;
mod normalization;
mod organization_routing;
mod plan_context;
mod policy;
mod progress_tracking;
mod project_analyzer;
mod quality_scoring;
mod rag_context;
mod reasoning_engine;
mod reflection_engine;
mod reporting;
mod runtime_environment;
mod runtime_loop;
mod scaling_management;
mod stage_prompting;
pub(crate) mod team_templates;
mod text_parsing;
mod verification_inference;
mod work_classification;
mod workstream_agent;

use self::cli_resolution::*;
use self::cycle_reporting::{
    CycleSummaryArgs, HistoryReindexDispatchArgs, RagReindexDispatchArgs,
    clear_cycle_report_progress, dispatch_history_reindex, dispatch_rag_reindex,
    extract_summary_title, generate_cycle_summary, load_review_completion_pct,
    read_cycle_report_progress,
};
use self::directive_parser::*;
use self::failure_detection::*;
use self::git_worktree::*;
use self::normalization::*;
use self::plan_context::*;
use self::progress_tracking::*;
use self::quality_scoring::*;
use self::runtime_loop::*;
use self::scaling_management::*;
use self::text_parsing::*;
use self::verification_inference::*;
use self::work_classification::*;

use self::agent_docs::sync_agent_knowledge_docs;
#[cfg(test)]
use self::bounded_contexts::task::{
    infer_failed_stage_from_blocked_reason, infer_resume_status_from_pause_message,
};
use self::bounded_contexts::{
    directive::{
        aggregate_directive_status, build_directive_based_dod,
        enforce_feature_development_structured_fields,
        merge_instruction_with_forced_feature_conversion, merge_instruction_with_structured_fields,
        validate_required_structured_fields, validate_task_required_structured_fields,
    },
    member_scoring_policy::{policy_distance, sanitize_policy_item},
    task::{
        find_next_runnable_task_index, infer_failed_stage_from_blocked_event,
        infer_resume_status_from_paused_event, is_done_task_status, is_paused_task_status,
        is_runtime_stop_cancellation_reason, is_task_pause_cancellation_reason,
        normalize_resume_target_status, retry_status_from_stage, task_state_bucket,
    },
};
use self::directive_routing::resolve_directive_target_chiefs;
use self::follow_up::{
    build_compound_follow_up_suggestion, follow_up_directive_marker,
    is_runtime_control_split_backlog_follow_up_instruction,
    task_requires_runtime_control_split_backlog_gate,
};
use self::member_score_policy::{
    PendingPolicyApproval, PolicyHistoryEntry, append_policy_history, clear_pending_approval,
    default_approval_expiry, policy_fingerprint, read_pending_approval, read_policy_history,
    read_policy_override, write_pending_approval, write_policy_override,
};
use self::organization_routing::{
    WorkMemberScoringPolicy, WorkRoutingPolicy, build_effective_reports_to_map,
    build_org_chart_groups, build_work_execution_plan, infer_org_level_from_role_name,
    org_level_priority, resolve_group_root_id, resolve_stage_executors, resolve_team_lead_id,
    sorted_agent_refs, summarize_work_execution_plan,
};
use self::policy::{
    ApprovalRuleDef, OPERATING_MODE_ADAPTIVE, ORG_LEVELS, RISK_LEVEL_HIGH, RISK_LEVEL_UNKNOWN,
    TRANSITION_COMPOUND_TO_CYCLE_END, allowed_command_org_levels, build_transition_key,
    has_approved_transition, has_user_approved_transition, load_approval_rules,
    normalize_operating_mode, normalize_risk_level, normalize_stage_name, normalize_transition_key,
    read_operating_mode_from_config, read_policy_hash_for_paths, read_runtime_guideline_content,
    read_runtime_policy_context, runtime_guideline_path_for_paths,
};
use self::rag_context::{
    RagStageContext, build_llm_guideline_excerpt_with_rag, build_template_stage_message_with_rag,
};
use self::reporting::{
    read_recent_metrics_events, summarize_context_warnings, summarize_member_score_tuning,
    summarize_reason_code_breakdown, summarize_stage_input_token_calibration,
    summarize_stage_input_tokens,
};
use self::runtime_environment::{
    discover_learning_engine_root, discover_rag_engine_root_runtime, format_exit_status_detail,
    is_binary_installed, resolve_uv_binary_runtime,
};
use self::stage_prompting::build_auto_stage_command;

use crate::{
    application::{
        dto::{
            envelope::build_envelope,
            runtime::{
                RuntimeAgentGuidelineRoleItem, RuntimeAgentGuidelinesResponse,
                RuntimeAgentMessageResponse, RuntimeAgentStreamPayload, RuntimeApprovalRuleItem,
                RuntimeApprovalValidateApprover, RuntimeApprovalValidateResponse,
                RuntimeCommandResponse, RuntimeDirectiveDraftResponse, RuntimeDirectiveResponse,
                RuntimeDirectiveStatusResponse, RuntimeErrorPayload,
                RuntimeExecutionSettingsRequest, RuntimeLogPayload,
                RuntimeMemberScorePolicyApplyResponse, RuntimeMemberScorePolicyApproveResponse,
                RuntimeMemberScorePolicyItem, RuntimeMemberScorePolicyPreviewResponse,
                RuntimeMemberScorePolicyRollbackResponse, RuntimeMetricsResponse,
                RuntimeMigrateAgentsResponse, RuntimeMigrateDetail, RuntimeOperatingModeResponse,
                RuntimeOrgChartNodeItem, RuntimeOrgChartResponse, RuntimeProvidersResponse,
                RuntimeScalingDecisionItem, RuntimeScalingLeadStatus, RuntimeScalingMembersStatus,
                RuntimeScalingPolicyItem, RuntimeScalingPolicyResponse,
                RuntimeScalingPolicySaveResponse, RuntimeScalingReconcileResponse,
                RuntimeScalingSocketPayload, RuntimeScalingStatusResponse, RuntimeSettingsResponse,
                RuntimeSnapshot, RuntimeUserApprovalResponse, RuntimeWorktreeDeleteResponse,
                RuntimeWorktreeItemResponse, RuntimeWorktreesResponse,
            },
        },
        errors::ApplicationError,
        ports::outbound::{
            LlmGenerationInput, LlmPort, ResetMode, RuntimeExecutionSettings, RuntimePaths,
            RuntimeRepository, RuntimeUserAgent, RuntimeUserLayout, RuntimeUserSettings,
        },
    },
    domain::runtime::{
        ExecutionMode, InstructionPolicyContext, LiveStateFile, ROLE_PROMPT_VERSION, RuntimeEvent,
        RuntimeStateFile, STAGES, WorkTask, build_agent_instruction, default_stage_message,
        determine_execution_mode, role_prompt, stage_level, stage_prompt, stages_for_mode,
        transition_task_status, truncate_stream_payload, truncate_with_ellipsis,
        validate_optional_language,
    },
};

#[derive(Debug, Clone)]
pub struct WsPushEvent {
    pub workdir: Option<String>,
    pub payload: Value,
}

#[derive(Debug, Clone)]
pub struct RuntimeConfig {
    pub loop_interval_ms: u64,
    pub events_tail_limit: usize,
    pub metrics_max_entries: usize,
    pub rag_engine_root: Option<PathBuf>,
    pub rag_reindex_on_init: bool,
    /// 프로젝트 컨텍스트 자동 재분석 주기 (초). 0 이면 비활성화.
    pub project_context_refresh_interval_sec: u64,
    /// WORK 기본 fast-mode 멀티 전환 기준: target_files 개수
    pub work_multi_target_files_threshold: usize,
    /// WORK 기본 fast-mode 멀티 전환 기준: 도메인 개수
    pub work_multi_domain_threshold: usize,
    /// WORK 기본 fast-mode 멀티 전환 기준: required roles 개수
    pub work_multi_required_roles_threshold: usize,
    /// WORK 멀티 실행 시 low/unknown risk member 수
    pub work_multi_low_risk_member_limit: usize,
    /// WORK 멀티 실행 시 high risk member 수
    pub work_multi_high_risk_member_limit: usize,
    /// WORK member 라우팅 스코어 가중치 (설정 가능)
    pub work_member_score_base_implementation_bonus: i32,
    pub work_member_score_backend_match_bonus: i32,
    pub work_member_score_backend_fallback_bonus: i32,
    pub work_member_score_rag_match_bonus: i32,
    pub work_member_score_rag_fallback_bonus: i32,
    pub work_member_score_frontend_match_bonus: i32,
    pub work_member_score_frontend_fallback_bonus: i32,
    pub work_member_score_quality_match_bonus: i32,
    pub work_member_score_quality_fallback_bonus: i32,
    pub work_member_score_high_risk_bonus: i32,
    /// WORK 완료 판정: target_files 적중률 하한 (0.0~1.0)
    pub work_target_file_hit_ratio_threshold: f64,
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        Self {
            loop_interval_ms: std::env::var("AGENT_COMPANY_LOOP_INTERVAL_MS")
                .ok()
                .and_then(|v| v.parse::<u64>().ok())
                .unwrap_or(1500),
            events_tail_limit: 30,
            metrics_max_entries: std::env::var("AGENT_COMPANY_METRICS_MAX_ENTRIES")
                .ok()
                .and_then(|v| v.parse::<usize>().ok())
                .filter(|v| *v > 0)
                .unwrap_or(20_000)
                .max(5_000)
                .max(140),
            rag_engine_root: None,
            rag_reindex_on_init: false,
            project_context_refresh_interval_sec: std::env::var(
                "AGENT_COMPANY_PROJECT_CONTEXT_REFRESH_SEC",
            )
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(300), // 기본 5분
            work_multi_target_files_threshold: std::env::var(
                "AGENT_COMPANY_WORK_MULTI_TARGET_FILES_THRESHOLD",
            )
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .filter(|v| *v > 0)
            .unwrap_or(4),
            work_multi_domain_threshold: std::env::var("AGENT_COMPANY_WORK_MULTI_DOMAIN_THRESHOLD")
                .ok()
                .and_then(|v| v.parse::<usize>().ok())
                .filter(|v| *v > 0)
                .unwrap_or(2),
            work_multi_required_roles_threshold: std::env::var(
                "AGENT_COMPANY_WORK_MULTI_REQUIRED_ROLES_THRESHOLD",
            )
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .filter(|v| *v > 0)
            .unwrap_or(2),
            work_multi_low_risk_member_limit: std::env::var(
                "AGENT_COMPANY_WORK_MULTI_LOW_RISK_MEMBER_LIMIT",
            )
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .filter(|v| *v > 0)
            .unwrap_or(2),
            work_multi_high_risk_member_limit: std::env::var(
                "AGENT_COMPANY_WORK_MULTI_HIGH_RISK_MEMBER_LIMIT",
            )
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .filter(|v| *v > 0)
            .unwrap_or(3),
            work_member_score_base_implementation_bonus: std::env::var(
                "AGENT_COMPANY_WORK_MEMBER_SCORE_BASE_IMPLEMENTATION_BONUS",
            )
            .ok()
            .and_then(|v| v.parse::<i32>().ok())
            .unwrap_or(2)
            .max(0),
            work_member_score_backend_match_bonus: std::env::var(
                "AGENT_COMPANY_WORK_MEMBER_SCORE_BACKEND_MATCH_BONUS",
            )
            .ok()
            .and_then(|v| v.parse::<i32>().ok())
            .unwrap_or(6)
            .max(0),
            work_member_score_backend_fallback_bonus: std::env::var(
                "AGENT_COMPANY_WORK_MEMBER_SCORE_BACKEND_FALLBACK_BONUS",
            )
            .ok()
            .and_then(|v| v.parse::<i32>().ok())
            .unwrap_or(1)
            .max(0),
            work_member_score_rag_match_bonus: std::env::var(
                "AGENT_COMPANY_WORK_MEMBER_SCORE_RAG_MATCH_BONUS",
            )
            .ok()
            .and_then(|v| v.parse::<i32>().ok())
            .unwrap_or(6)
            .max(0),
            work_member_score_rag_fallback_bonus: std::env::var(
                "AGENT_COMPANY_WORK_MEMBER_SCORE_RAG_FALLBACK_BONUS",
            )
            .ok()
            .and_then(|v| v.parse::<i32>().ok())
            .unwrap_or(1)
            .max(0),
            work_member_score_frontend_match_bonus: std::env::var(
                "AGENT_COMPANY_WORK_MEMBER_SCORE_FRONTEND_MATCH_BONUS",
            )
            .ok()
            .and_then(|v| v.parse::<i32>().ok())
            .unwrap_or(6)
            .max(0),
            work_member_score_frontend_fallback_bonus: std::env::var(
                "AGENT_COMPANY_WORK_MEMBER_SCORE_FRONTEND_FALLBACK_BONUS",
            )
            .ok()
            .and_then(|v| v.parse::<i32>().ok())
            .unwrap_or(1)
            .max(0),
            work_member_score_quality_match_bonus: std::env::var(
                "AGENT_COMPANY_WORK_MEMBER_SCORE_QUALITY_MATCH_BONUS",
            )
            .ok()
            .and_then(|v| v.parse::<i32>().ok())
            .unwrap_or(4)
            .max(0),
            work_member_score_quality_fallback_bonus: std::env::var(
                "AGENT_COMPANY_WORK_MEMBER_SCORE_QUALITY_FALLBACK_BONUS",
            )
            .ok()
            .and_then(|v| v.parse::<i32>().ok())
            .unwrap_or(1)
            .max(0),
            work_member_score_high_risk_bonus: std::env::var(
                "AGENT_COMPANY_WORK_MEMBER_SCORE_HIGH_RISK_BONUS",
            )
            .ok()
            .and_then(|v| v.parse::<i32>().ok())
            .unwrap_or(2)
            .max(0),
            work_target_file_hit_ratio_threshold: std::env::var(
                "AGENT_COMPANY_WORK_TARGET_FILE_HIT_RATIO_THRESHOLD",
            )
            .ok()
            .and_then(|v| v.parse::<f64>().ok())
            .filter(|v| (0.0..=1.0).contains(v))
            .unwrap_or(0.5),
        }
    }
}

pub(super) struct PreparedDirectiveInstruction {
    normalized_instruction: String,
    structured_fields: DirectiveStructuredFields,
    notices: Vec<String>,
}

pub(super) fn prepare_directive_instruction_from_fields(
    raw_instruction: &str,
    risk_level: &str,
    parsed_fields: DirectiveStructuredFields,
    file_candidates: &[String],
    project_context: Option<&project_analyzer::ProjectContext>,
    force_feature_conversion: bool,
) -> Result<PreparedDirectiveInstruction, ApplicationError> {
    let had_missing_required_fields = validate_required_structured_fields(&parsed_fields).is_err();
    let (mut structured_fields, notices) = if had_missing_required_fields {
        build_simple_mode_structured_fields(
            parsed_fields,
            raw_instruction,
            risk_level,
            file_candidates,
            project_context,
        )
    } else {
        (parsed_fields, Vec::new())
    };

    if force_feature_conversion {
        structured_fields = enforce_feature_development_structured_fields(structured_fields);
    }

    let normalized_instruction = if force_feature_conversion {
        merge_instruction_with_forced_feature_conversion(raw_instruction, &structured_fields)
    } else if had_missing_required_fields {
        merge_instruction_with_structured_fields(raw_instruction, &structured_fields)
    } else {
        raw_instruction.trim().to_string()
    };

    Ok(PreparedDirectiveInstruction {
        normalized_instruction,
        structured_fields,
        notices,
    })
}

#[derive(Debug, Default)]
struct LogBuffers {
    stdout: VecDeque<String>,
    stderr: VecDeque<String>,
}

impl LogBuffers {
    fn push_stdout(&mut self, line: String) {
        self.stdout.push_front(line);
        while self.stdout.len() > 80 {
            let _ = self.stdout.pop_back();
        }
    }

    fn push_stderr(&mut self, line: String) {
        self.stderr.push_front(line);
        while self.stderr.len() > 80 {
            let _ = self.stderr.pop_back();
        }
    }

    fn stdout_vec(&self) -> Vec<String> {
        self.stdout.iter().cloned().collect()
    }

    fn stderr_vec(&self) -> Vec<String> {
        self.stderr.iter().cloned().collect()
    }
}

#[derive(Debug)]
struct ActiveRuntime {
    stop_tx: Option<oneshot::Sender<String>>,
    join_handle: JoinHandle<()>,
    logs: Arc<RwLock<LogBuffers>>,
}

#[derive(Debug)]
struct ActiveCommand {
    runtime_workdir: PathBuf,
    work_id: Option<String>,
    agent: String,
    cancel_tx: Option<oneshot::Sender<String>>,
}

#[derive(Debug, Default)]
struct RuntimeExecutionState {
    active_runtimes: HashMap<String, ActiveRuntime>,
    last_active_workdir: Option<String>,
    active_commands: HashMap<String, ActiveCommand>,
    /// Phase 57: workdirs whose runtime loop is paused (loop skips iteration while in this set)
    paused_workdirs: HashSet<String>,
}

#[derive(Debug, Clone)]
enum CommandExecutionOutcome {
    Succeeded,
    Failed(String),
}

impl CommandExecutionOutcome {
    fn failed(message: impl Into<String>) -> Self {
        Self::Failed(message.into())
    }

    fn is_success(&self) -> bool {
        matches!(self, Self::Succeeded)
    }

    fn message(&self) -> Option<&str> {
        match self {
            Self::Succeeded => None,
            Self::Failed(message) => Some(message.as_str()),
        }
    }
}

#[derive(Clone)]
pub struct RuntimeControlService {
    repository: Arc<dyn RuntimeRepository>,
    llm: Arc<dyn LlmPort>,
    config: RuntimeConfig,
    state: Arc<Mutex<RuntimeExecutionState>>,
    push_tx: broadcast::Sender<WsPushEvent>,
    /// workdir → 루프 즉시 깨우기 Notify (Directive 제출·승인 시 호출)
    loop_wakeups: Arc<Mutex<HashMap<String, Arc<Notify>>>>,
}

const CHANNEL_PLAN: &str = "plan";
const CHANNEL_WORK: &str = "work";
const CHANNEL_REVIEW: &str = "review";
const CHANNEL_RISK: &str = "risk";
const DIRECTIVE_STATUS_SUBMITTED: &str = "submitted";
const DIRECTIVE_STATUS_ROUTED: &str = "routed";
const RUNTIME_CONTROL_SPLIT_BACKLOG_BLOCKED_SUFFIX: &str = "::RUNTIME_CONTROL_SPLIT_BACKLOG";
const CODE_CHANGE_SCOPE_HINTS: [&str; 22] = [
    "코드 변경",
    "코드 수정",
    "소스 수정",
    "소스 코드",
    "파일 수정",
    "모듈",
    "함수",
    "클래스",
    "구현",
    "버그",
    "리팩토링",
    "src/",
    "mcp-server/",
    "web/src/",
    ".rs",
    ".ts",
    ".tsx",
    ".js",
    ".jsx",
    ".py",
    ".go",
    ".java",
];
const CODE_CHANGE_ACTIONABLE_SCOPE_HINTS: [&str; 26] = [
    "코드 변경",
    "코드 수정",
    "소스 수정",
    "소스 코드",
    "파일 수정",
    "src/",
    "mcp-server/",
    "web/src/",
    ".rs",
    ".ts",
    ".tsx",
    ".js",
    ".jsx",
    ".py",
    ".go",
    ".java",
    "함수",
    "클래스",
    "테스트",
    "test",
    "api",
    "backend",
    "frontend",
    "server",
    "feature",
    "bug",
];
const CODE_CHANGE_STRONG_SCOPE_HINTS: [&str; 19] = [
    "src/",
    "mcp-server/",
    "web/src/",
    ".rs",
    ".ts",
    ".tsx",
    ".js",
    ".jsx",
    ".py",
    ".go",
    ".java",
    "함수",
    "클래스",
    "테스트",
    "test",
    "구현",
    "리팩토링",
    "patch",
    "fix",
];
const CODE_CHANGE_CONTEXT_HINTS: [&str; 10] = [
    "코드",
    "소스",
    "테스트",
    "test",
    "api",
    "backend",
    "frontend",
    "server",
    "feature",
    "bug",
];
const CODE_CHANGE_ACTION_HINTS: [&str; 20] = [
    "수정",
    "변경",
    "구현",
    "추가",
    "삭제",
    "개선",
    "보강",
    "리팩토링",
    "패치",
    "fix",
    "implement",
    "add",
    "remove",
    "delete",
    "improve",
    "refactor",
    "patch",
    "업데이트",
    "update",
    "해결",
];
const CODE_CHANGE_POLICY_ONLY_HINTS: [&str; 22] = [
    "코드 변경형 작업만 허용",
    "코드 변경형 작업만 허용한다",
    "코드 변경형 작업만 허용됩니다",
    "코드 변경형 작업만 진행",
    "코드 변경형 작업만 수행",
    "코드 변경 작업만 허용",
    "코드 변경만 허용",
    "코드 변경형만 허용",
    "코드-변경형 작업만 허용",
    "이번 사이클부터 코드 변경형 작업만 허용",
    "code-change-only",
    "code-change-only policy",
    "code change-only",
    "code-change only",
    "code change only",
    "code_change_only",
    "code changes-only",
    "code changes only",
    "only code change",
    "only code changes",
    "only code changes are allowed",
    "code modifications only",
];
const CODE_CHANGE_NEGATION_HINTS: [&str; 15] = [
    "코드 변경 없이",
    "코드 수정 없이",
    "수정 없이",
    "변경 없이",
    "수정하지 않고",
    "수정하지 말",
    "변경하지 않고",
    "변경하지 말",
    "no code change",
    "no code changes",
    "without code change",
    "without code changes",
    "do not modify",
    "don't modify",
    "readonly",
];
const ARTIFACT_FOCUSED_HINTS: [&str; 22] = [
    "문서",
    "보고서",
    "회의록",
    "요약",
    "정리",
    "계획서",
    "계획 문서",
    "chief brief",
    "chief-brief",
    "execution plan",
    "execution-plan",
    "dashboard",
    "산출물",
    "outputdir",
    "document",
    "documentation",
    "docs",
    "readme",
    "report",
    "summary",
    "minutes",
    "meeting notes",
];
const ARTIFACT_ONLY_OVERRIDE_HINTS: [&str; 2] = ["테스트 계획", "test plan"];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DirectiveRecord {
    directive_id: String,
    workdir: String,
    issued_by: String,
    instruction: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    structured_fields: Option<DirectiveStructuredFields>,
    priority: String,
    operating_mode: String,
    risk_level: String,
    status: String,
    target_chiefs: Vec<String>,
    due_by: String,
    created_at: String,
    updated_at: String,
}

#[derive(Debug, Clone)]
pub struct CreateAgentInput {
    pub workdir: String,
    pub agent_type: String,
    pub display_name: String,
    pub persona_summary: String,
    pub org_level: String,
    pub role_name: String,
    pub primary_goal: String,
    pub reports_to: Option<String>,
    // AGENTS.md Section 4 — persona minimum fields
    pub tone: Option<String>,
    pub strengths: Vec<String>,
    pub limitations: Vec<String>,
    pub primary_kpis: Vec<String>,
    /// Phase 59: per-agent model override
    pub model_override: Option<String>,
    /// P4: domain specialization
    pub domain: Option<String>,
}

#[derive(Debug, Clone)]
pub struct UpdateAgentInput {
    pub workdir: String,
    pub agent_id: String,
    pub agent_type: Option<String>,
    pub display_name: Option<String>,
    pub persona_summary: Option<String>,
    pub org_level: Option<String>,
    pub role_name: Option<String>,
    pub primary_goal: Option<String>,
    pub reports_to: Option<Option<String>>,
    // AGENTS.md Section 4 — persona minimum fields (all optional for partial update)
    pub tone: Option<String>,
    pub strengths: Option<Vec<String>>,
    pub limitations: Option<Vec<String>>,
    pub primary_kpis: Option<Vec<String>>,
    /// Phase 59: per-agent model override (None = keep existing)
    pub model_override: Option<String>,
    /// P4: domain specialization (None = keep existing)
    pub domain: Option<String>,
}

fn runtime_member_score_policy_from_config(config: &RuntimeConfig) -> RuntimeMemberScorePolicyItem {
    RuntimeMemberScorePolicyItem {
        base_implementation_profile_bonus: config.work_member_score_base_implementation_bonus,
        backend_match_bonus: config.work_member_score_backend_match_bonus,
        backend_fallback_bonus: config.work_member_score_backend_fallback_bonus,
        rag_match_bonus: config.work_member_score_rag_match_bonus,
        rag_fallback_bonus: config.work_member_score_rag_fallback_bonus,
        frontend_match_bonus: config.work_member_score_frontend_match_bonus,
        frontend_fallback_bonus: config.work_member_score_frontend_fallback_bonus,
        quality_match_bonus: config.work_member_score_quality_match_bonus,
        quality_fallback_bonus: config.work_member_score_quality_fallback_bonus,
        high_risk_bonus: config.work_member_score_high_risk_bonus,
    }
}

fn sanitize_member_score_policy(
    policy: RuntimeMemberScorePolicyItem,
) -> RuntimeMemberScorePolicyItem {
    sanitize_policy_item(policy)
}

fn member_score_policy_distance(
    left: &RuntimeMemberScorePolicyItem,
    right: &RuntimeMemberScorePolicyItem,
) -> i32 {
    policy_distance(left, right)
}

#[derive(Debug, Clone)]
struct MemberScorePolicyPreviewData {
    current: RuntimeMemberScorePolicyItem,
    proposed: RuntimeMemberScorePolicyItem,
    before: crate::application::dto::runtime::RuntimeMemberScoreTuningSummary,
    projected_after: crate::application::dto::runtime::RuntimeMemberScoreTuningSummary,
    recommendation_distance_before: i32,
    recommendation_distance_after: i32,
}

impl RuntimeControlService {
    pub fn new(
        repository: Arc<dyn RuntimeRepository>,
        llm: Arc<dyn LlmPort>,
        config: RuntimeConfig,
    ) -> Self {
        let (push_tx, _rx) = broadcast::channel(512);
        Self {
            repository,
            llm,
            config,
            state: Arc::new(Mutex::new(RuntimeExecutionState::default())),
            push_tx,
            loop_wakeups: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<WsPushEvent> {
        self.push_tx.subscribe()
    }

    pub fn providers(&self) -> RuntimeProvidersResponse {
        RuntimeProvidersResponse {
            providers: [
                build_provider_status_item("codex", "codex"),
                build_provider_status_item("claude", "claude"),
                build_provider_status_item("gemini", "gemini"),
            ]
            .to_vec(),
        }
    }

    pub async fn settings(&self) -> Result<RuntimeSettingsResponse, ApplicationError> {
        let settings_path = self.repository.user_settings_path()?;
        let loaded = self.repository.read_user_settings().await?;
        let normalized = normalize_runtime_user_settings(loaded);

        self.repository.write_user_settings(&normalized).await?;

        Ok(RuntimeSettingsResponse {
            workdir: normalized.workdir,
            workdirs: normalized.workdirs,
            settings_path: settings_path.to_string_lossy().to_string(),
            execution: to_runtime_execution_settings_response(&normalized.execution),
        })
    }

    pub async fn save_settings(
        &self,
        workdir: Option<String>,
        workdirs: Vec<String>,
        execution: Option<RuntimeExecutionSettingsRequest>,
    ) -> Result<RuntimeSettingsResponse, ApplicationError> {
        let settings_path = self.repository.user_settings_path()?;
        let current = normalize_runtime_user_settings(self.repository.read_user_settings().await?);
        let merged_execution = merge_runtime_execution_settings(current.execution, execution);
        let normalized = normalize_runtime_user_settings(RuntimeUserSettings {
            workdir,
            workdirs,
            execution: merged_execution,
        });
        self.repository.write_user_settings(&normalized).await?;
        self.reconcile_always_on_runtimes(&normalized.workdirs)
            .await;

        Ok(RuntimeSettingsResponse {
            workdir: normalized.workdir,
            workdirs: normalized.workdirs,
            settings_path: settings_path.to_string_lossy().to_string(),
            execution: to_runtime_execution_settings_response(&normalized.execution),
        })
    }

    pub async fn start_configured_runtimes(&self) {
        let loaded = match self.repository.read_user_settings().await {
            Ok(value) => value,
            Err(err) => {
                warn!("always-on runtime bootstrap skipped: {}", err);
                return;
            }
        };

        let normalized = normalize_runtime_user_settings(loaded);
        self.reconcile_always_on_runtimes(&normalized.workdirs)
            .await;
    }

    pub async fn worktrees(
        &self,
        workdir: String,
    ) -> Result<RuntimeWorktreesResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let key = normalized.to_string_lossy().to_string();
        let items = list_runtime_worktrees(&normalized)
            .await
            .map_err(ApplicationError::Runtime)?;
        let responses = items
            .into_iter()
            .map(|item| RuntimeWorktreeItemResponse {
                key: item.key,
                path: item.path.to_string_lossy().to_string(),
                branch: item.branch,
                head: item.head,
            })
            .collect::<Vec<_>>();

        Ok(RuntimeWorktreesResponse {
            workdir: key,
            root: normalized
                .join(".agentCompany")
                .join("worktrees")
                .to_string_lossy()
                .to_string(),
            items: responses,
        })
    }

    pub async fn delete_worktrees(
        &self,
        workdir: String,
        key: Option<String>,
        all: bool,
    ) -> Result<RuntimeWorktreeDeleteResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        if all {
            let items = list_runtime_worktrees(&normalized)
                .await
                .map_err(ApplicationError::Runtime)?;
            if items.is_empty() {
                return Ok(RuntimeWorktreeDeleteResponse {
                    ok: true,
                    message: "삭제할 worktree가 없습니다.".to_string(),
                    removed: Vec::new(),
                    failed: Vec::new(),
                });
            }

            let mut removed = Vec::new();
            let mut failed = Vec::new();
            for item in items {
                match remove_runtime_worktree_by_key(&normalized, &item.key).await {
                    Ok(summary) => removed.push(summary),
                    Err(error) => failed.push(format!("{}: {}", item.key, error)),
                }
            }

            return Ok(RuntimeWorktreeDeleteResponse {
                ok: failed.is_empty(),
                message: format!(
                    "worktree 정리 완료: removed={} failed={}",
                    removed.len(),
                    failed.len()
                ),
                removed,
                failed,
            });
        }

        let target_key = key
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .ok_or_else(|| {
                ApplicationError::Validation(
                    "삭제할 worktree key를 지정해 주세요. (또는 all=true)".to_string(),
                )
            })?;
        let removed = remove_runtime_worktree_by_key(&normalized, &target_key)
            .await
            .map_err(ApplicationError::Runtime)?;

        Ok(RuntimeWorktreeDeleteResponse {
            ok: true,
            message: "worktree를 삭제했습니다.".to_string(),
            removed: vec![removed],
            failed: Vec::new(),
        })
    }

    pub async fn operating_mode(
        &self,
        workdir: String,
    ) -> Result<RuntimeOperatingModeResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let paths = self.repository.resolve_paths(normalized.clone());
        let key = normalized.to_string_lossy().to_string();
        let mode = read_operating_mode_from_config(&paths).await?;

        Ok(RuntimeOperatingModeResponse {
            workdir: key,
            operating_mode: mode,
            available_modes: vec![OPERATING_MODE_ADAPTIVE.to_string()],
            initialized: paths.config_path.exists(),
            config_path: paths.config_path.to_string_lossy().to_string(),
        })
    }

    pub async fn save_operating_mode(
        &self,
        workdir: String,
        operating_mode: String,
    ) -> Result<RuntimeOperatingModeResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let paths = self.repository.resolve_paths(normalized.clone());
        let key = normalized.to_string_lossy().to_string();
        let normalized_mode = normalize_operating_mode(&operating_mode)?;

        if !paths.config_path.exists() {
            return Err(ApplicationError::Validation(
                "워크스페이스가 초기화되지 않았습니다. 먼저 Runtime 초기화를 실행해 주세요."
                    .to_string(),
            ));
        }

        let current_mode = read_operating_mode_from_config(&paths).await?;
        if current_mode == normalized_mode {
            return Ok(RuntimeOperatingModeResponse {
                workdir: key,
                operating_mode: current_mode,
                available_modes: vec![OPERATING_MODE_ADAPTIVE.to_string()],
                initialized: true,
                config_path: paths.config_path.to_string_lossy().to_string(),
            });
        }
        ensure_mode_change_cycle_boundary(self.repository.as_ref(), &paths).await?;

        let raw = fs::read_to_string(&paths.config_path).await?;
        let mut config = serde_json::from_str::<Value>(&raw).unwrap_or_else(|_| json!({}));
        if !config.is_object() {
            config = json!({});
        }

        if let Some(object) = config.as_object_mut() {
            object.insert(
                "operatingMode".to_string(),
                Value::String(normalized_mode.clone()),
            );
            object.insert(
                "updatedAt".to_string(),
                Value::String(Utc::now().to_rfc3339()),
            );
        }

        let encoded = serde_json::to_string_pretty(&config)?;
        fs::write(&paths.config_path, format!("{encoded}\n")).await?;

        if let Err(err) = append_metrics_event(
            &paths,
            json!({
                "eventType": "mode.changed",
                "timestamp": Utc::now().to_rfc3339(),
                "workdir": key.clone(),
                "operatingMode": normalized_mode.clone(),
            }),
            self.config.metrics_max_entries,
        )
        .await
        {
            error!("failed to append mode.changed metric event: {}", err);
        }

        Ok(RuntimeOperatingModeResponse {
            workdir: key,
            operating_mode: normalized_mode,
            available_modes: vec![OPERATING_MODE_ADAPTIVE.to_string()],
            initialized: true,
            config_path: paths.config_path.to_string_lossy().to_string(),
        })
    }

    pub async fn metrics_events(
        &self,
        workdir: String,
        limit: usize,
    ) -> Result<RuntimeMetricsResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let paths = self.repository.resolve_paths(normalized.clone());
        let safe_limit = if limit == 0 { 200 } else { limit.min(2_000) };
        let (source_path, selected) = read_recent_metrics_events(&paths, safe_limit).await?;
        let current_scoring_policy = self.resolve_effective_member_score_policy(&paths).await?;
        let stage_input_tokens = summarize_stage_input_tokens(&selected);
        let stage_token_calibration = summarize_stage_input_token_calibration(&selected);
        let context_warnings = summarize_context_warnings(&selected, 24);
        let blocked_reason_codes =
            summarize_reason_code_breakdown(&selected, "stage.execution.blocked", 16);
        let degraded_reason_codes =
            summarize_reason_code_breakdown(&selected, "context.degraded", 16);
        let member_score_tuning = Some(summarize_member_score_tuning(
            &selected,
            current_scoring_policy,
        ));

        Ok(RuntimeMetricsResponse {
            workdir: normalized.to_string_lossy().to_string(),
            count: selected.len(),
            source_path,
            stage_input_tokens,
            stage_token_calibration,
            context_warnings,
            blocked_reason_codes,
            degraded_reason_codes,
            member_score_tuning,
            events: selected,
        })
    }

    async fn build_member_score_policy_preview_data(
        &self,
        paths: &RuntimePaths,
        policy: Option<RuntimeMemberScorePolicyItem>,
    ) -> Result<MemberScorePolicyPreviewData, ApplicationError> {
        let (_, events) = read_recent_metrics_events(paths, 5_000).await?;
        let current = self.resolve_effective_member_score_policy(paths).await?;
        let before = summarize_member_score_tuning(&events, current.clone());
        let proposed =
            sanitize_member_score_policy(policy.unwrap_or_else(|| before.recommended.clone()));
        let projected_after = summarize_member_score_tuning(&events, proposed.clone());
        let recommendation_distance_before =
            member_score_policy_distance(&before.current, &before.recommended);
        let recommendation_distance_after =
            member_score_policy_distance(&proposed, &before.recommended);
        Ok(MemberScorePolicyPreviewData {
            current,
            proposed,
            before,
            projected_after,
            recommendation_distance_before,
            recommendation_distance_after,
        })
    }

    async fn resolve_effective_member_score_policy(
        &self,
        paths: &RuntimePaths,
    ) -> Result<RuntimeMemberScorePolicyItem, ApplicationError> {
        let base =
            sanitize_member_score_policy(runtime_member_score_policy_from_config(&self.config));
        match read_policy_override(paths).await {
            Ok(Some(policy)) => Ok(sanitize_member_score_policy(policy)),
            Ok(None) => Ok(base),
            Err(err) => {
                warn!("failed to read member score policy override: {}", err);
                Ok(base)
            }
        }
    }

    pub async fn preview_member_score_policy(
        &self,
        workdir: String,
        policy: Option<RuntimeMemberScorePolicyItem>,
    ) -> Result<RuntimeMemberScorePolicyPreviewResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let paths = self.repository.resolve_paths(normalized.clone());
        let request_id = format!("member-score-policy-preview-{}", uuid::Uuid::new_v4());
        let preview = self
            .build_member_score_policy_preview_data(&paths, policy)
            .await?;
        Ok(RuntimeMemberScorePolicyPreviewResponse {
            ok: true,
            request_id,
            message: "member score policy dry-run 비교를 완료했습니다.".to_string(),
            workdir: normalized.to_string_lossy().to_string(),
            current: preview.current,
            proposed: preview.proposed,
            before: preview.before,
            projected_after: preview.projected_after,
            recommendation_distance_before: preview.recommendation_distance_before,
            recommendation_distance_after: preview.recommendation_distance_after,
            requires_approval: true,
        })
    }

    pub async fn approve_member_score_policy(
        &self,
        workdir: String,
        policy: Option<RuntimeMemberScorePolicyItem>,
    ) -> Result<RuntimeMemberScorePolicyApproveResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let paths = self.repository.resolve_paths(normalized.clone());
        let request_id = format!("member-score-policy-approve-{}", uuid::Uuid::new_v4());
        let preview = self
            .build_member_score_policy_preview_data(&paths, policy)
            .await?;
        let approval_id = format!("msp-approval-{}", uuid::Uuid::new_v4());
        let approval_expires_at = default_approval_expiry();
        let pending = PendingPolicyApproval {
            approval_id: approval_id.clone(),
            created_at: Utc::now().to_rfc3339(),
            expires_at: approval_expires_at.clone(),
            policy_hash: policy_fingerprint(&preview.proposed),
            policy: preview.proposed.clone(),
        };
        let _ = write_pending_approval(&paths, &pending).await?;

        Ok(RuntimeMemberScorePolicyApproveResponse {
            ok: true,
            request_id,
            message: "member score policy 승인 토큰을 발급했습니다.".to_string(),
            workdir: normalized.to_string_lossy().to_string(),
            approval_id,
            approval_expires_at,
            proposed: preview.proposed,
            before: preview.before,
            projected_after: preview.projected_after,
            recommendation_distance_before: preview.recommendation_distance_before,
            recommendation_distance_after: preview.recommendation_distance_after,
        })
    }

    pub async fn apply_member_score_policy(
        &self,
        workdir: String,
        policy: Option<RuntimeMemberScorePolicyItem>,
        approval_id: Option<String>,
        force: bool,
    ) -> Result<RuntimeMemberScorePolicyApplyResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let paths = self.repository.resolve_paths(normalized.clone());
        let workdir_key = normalized.to_string_lossy().to_string();
        let request_id = format!("member-score-policy-{}", uuid::Uuid::new_v4());
        let preview = self
            .build_member_score_policy_preview_data(&paths, policy)
            .await?;
        let approved_id = approval_id
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string);

        if !force {
            let approved_id_value = approved_id.clone().ok_or_else(|| {
                ApplicationError::Validation(
                    "apply 전에 approve를 실행하고 approvalId를 전달해 주세요.".to_string(),
                )
            })?;
            let pending = read_pending_approval(&paths).await?.ok_or_else(|| {
                ApplicationError::Validation(
                    "유효한 승인 토큰이 없습니다. preview -> approve -> apply 순서로 진행해 주세요."
                        .to_string(),
                )
            })?;
            if pending.approval_id != approved_id_value {
                return Err(ApplicationError::Validation(format!(
                    "approvalId 불일치: expected={}, actual={}",
                    pending.approval_id, approved_id_value
                )));
            }
            let expires_at = chrono::DateTime::parse_from_rfc3339(&pending.expires_at)
                .ok()
                .map(|value| value.with_timezone(&Utc));
            if expires_at.map(|value| value <= Utc::now()).unwrap_or(true) {
                return Err(ApplicationError::Validation(
                    "approvalId가 만료되었습니다. 다시 approve를 실행해 주세요.".to_string(),
                ));
            }
            let expected_hash = policy_fingerprint(&preview.proposed);
            if pending.policy_hash != expected_hash {
                return Err(ApplicationError::Validation(
                    "approve 이후 정책 값이 변경되었습니다. 다시 approve를 실행해 주세요."
                        .to_string(),
                ));
            }
        }

        let applied = preview.proposed.clone();
        let policy_path = write_policy_override(&paths, &applied).await?;
        let after = preview.projected_after.clone();
        let recommendation_distance_before = preview.recommendation_distance_before;
        let recommendation_distance_after = preview.recommendation_distance_after;
        clear_pending_approval(&paths).await;
        let _ = append_policy_history(
            &paths,
            &PolicyHistoryEntry {
                entry_id: format!("member-score-policy-history-{}", uuid::Uuid::new_v4()),
                timestamp: Utc::now().to_rfc3339(),
                action: "apply".to_string(),
                request_id: request_id.clone(),
                approval_id: approved_id.clone(),
                note: None,
                previous_policy: Some(preview.current.clone()),
                applied_policy: applied.clone(),
                recommendation_distance_before,
                recommendation_distance_after,
            },
        )
        .await;

        if let Err(err) = append_metrics_event(
            &paths,
            json!({
                "eventType": "member-score-policy.applied",
                "timestamp": Utc::now().to_rfc3339(),
                "workdir": workdir_key.as_str(),
                "requestId": request_id.as_str(),
                "policyPath": policy_path.as_str(),
                "approvalId": approved_id.clone(),
                "force": force,
                "policy": applied.clone(),
                "before": {
                    "sampleCount": preview.before.sample_count,
                    "blockedRate": preview.before.blocked_rate,
                    "avgFileAccuracy": preview.before.avg_file_accuracy,
                    "reworkRate": preview.before.rework_rate,
                },
                "recommendationDistanceBefore": recommendation_distance_before,
                "recommendationDistanceAfter": recommendation_distance_after,
            }),
            self.config.metrics_max_entries,
        )
        .await
        {
            warn!("failed to append member score policy metric event: {}", err);
        }

        Ok(RuntimeMemberScorePolicyApplyResponse {
            ok: true,
            request_id,
            message: "member score policy를 적용했습니다.".to_string(),
            workdir: workdir_key,
            policy_path,
            applied,
            before: preview.before,
            after,
            recommendation_distance_before,
            recommendation_distance_after,
        })
    }

    pub async fn rollback_member_score_policy(
        &self,
        workdir: String,
        note: Option<String>,
    ) -> Result<RuntimeMemberScorePolicyRollbackResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let paths = self.repository.resolve_paths(normalized.clone());
        let workdir_key = normalized.to_string_lossy().to_string();
        let request_id = format!("member-score-policy-rollback-{}", uuid::Uuid::new_v4());
        let history = read_policy_history(&paths, 200).await?;
        let rollback_target = history
            .iter()
            .rev()
            .find_map(|entry| entry.previous_policy.clone())
            .ok_or_else(|| {
                ApplicationError::Validation(
                    "rollback 가능한 member score policy 이력이 없습니다.".to_string(),
                )
            })?;
        let preview = self
            .build_member_score_policy_preview_data(&paths, Some(rollback_target.clone()))
            .await?;
        let policy_path = write_policy_override(&paths, &rollback_target).await?;
        clear_pending_approval(&paths).await;
        let _ = append_policy_history(
            &paths,
            &PolicyHistoryEntry {
                entry_id: format!("member-score-policy-history-{}", uuid::Uuid::new_v4()),
                timestamp: Utc::now().to_rfc3339(),
                action: "rollback".to_string(),
                request_id: request_id.clone(),
                approval_id: None,
                note: note
                    .as_deref()
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(str::to_string),
                previous_policy: Some(preview.current.clone()),
                applied_policy: rollback_target.clone(),
                recommendation_distance_before: preview.recommendation_distance_before,
                recommendation_distance_after: preview.recommendation_distance_after,
            },
        )
        .await;

        if let Err(err) = append_metrics_event(
            &paths,
            json!({
                "eventType": "member-score-policy.rollback",
                "timestamp": Utc::now().to_rfc3339(),
                "workdir": workdir_key.as_str(),
                "requestId": request_id.as_str(),
                "policyPath": policy_path.as_str(),
                "rolledBackTo": rollback_target.clone(),
                "note": note,
                "recommendationDistanceBefore": preview.recommendation_distance_before,
                "recommendationDistanceAfter": preview.recommendation_distance_after,
            }),
            self.config.metrics_max_entries,
        )
        .await
        {
            warn!(
                "failed to append member score rollback metric event: {}",
                err
            );
        }

        Ok(RuntimeMemberScorePolicyRollbackResponse {
            ok: true,
            request_id,
            message: "member score policy를 직전 상태로 롤백했습니다.".to_string(),
            workdir: workdir_key,
            policy_path,
            rolled_back_to: rollback_target,
            before: preview.before,
            after: preview.projected_after,
            recommendation_distance_before: preview.recommendation_distance_before,
            recommendation_distance_after: preview.recommendation_distance_after,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn receive_agent_message(
        &self,
        workdir: String,
        work_id: String,
        from_agent: String,
        to_agent: String,
        channel: String,
        operating_mode: String,
        risk_level: String,
        summary: String,
        required_action: String,
        required_approver: String,
        due_by: String,
    ) -> Result<RuntimeAgentMessageResponse, ApplicationError> {
        let normalized_workdir = normalize_workdir(&workdir)?;
        let key = normalized_workdir.to_string_lossy().to_string();
        let paths = self.repository.resolve_paths(normalized_workdir.clone());

        let runtime_mode = read_operating_mode_from_config(&paths).await?;
        let normalized_operating_mode = normalize_operating_mode(&operating_mode)?;
        if runtime_mode != normalized_operating_mode {
            return Err(ApplicationError::Validation(format!(
                "operatingMode 불일치: runtime={}, message={}",
                runtime_mode, normalized_operating_mode
            )));
        }

        let normalized_work_id = normalize_agent_field(&work_id, "workId")?;
        let normalized_from_agent = normalize_agent_field(&from_agent, "fromAgent")?;
        let normalized_to_agent = normalize_agent_field(&to_agent, "toAgent")?;
        let normalized_channel = normalize_message_channel(&channel)?;
        let normalized_risk_level = normalize_required_risk_level(&risk_level)?;
        let normalized_summary = normalize_agent_field(&summary, "summary")?;
        let normalized_required_action = normalize_agent_field(&required_action, "requiredAction")?;
        let normalized_required_approver =
            normalize_agent_field(&required_approver, "requiredApprover")?;
        let normalized_due_by = normalize_due_by(&due_by)?;
        let settings = self.repository.read_user_agents().await?;
        let workdir_agents = settings.workdirs.get(&key).cloned().unwrap_or_default();
        if workdir_agents.is_empty() {
            return Err(ApplicationError::Validation(
                "현재 workdir에 등록된 에이전트가 없습니다. 에이전트 등록 후 메시지를 전송해 주세요."
                    .to_string(),
            ));
        }
        let from_agent_entity = resolve_runtime_agent(&workdir_agents, &normalized_from_agent)?
            .ok_or_else(|| {
                ApplicationError::Validation(format!(
                    "fromAgent가 현재 workdir 에이전트 목록에 없습니다: {}",
                    normalized_from_agent
                ))
            })?;
        let to_agent_entity = resolve_runtime_agent(&workdir_agents, &normalized_to_agent)?
            .ok_or_else(|| {
                ApplicationError::Validation(format!(
                    "toAgent가 현재 workdir 에이전트 목록에 없습니다: {}",
                    normalized_to_agent
                ))
            })?;
        if from_agent_entity.id == to_agent_entity.id {
            return Err(ApplicationError::Validation(
                "fromAgent와 toAgent는 서로 달라야 합니다.".to_string(),
            ));
        }

        if normalized_risk_level == RISK_LEVEL_HIGH
            && !normalized_required_approver
                .to_lowercase()
                .contains("orchestrator")
            && !normalized_required_approver
                .to_lowercase()
                .contains("chief")
        {
            return Err(ApplicationError::Validation(
                "riskLevel=high에서는 requiredApprover를 orchestrator로 지정해야 합니다."
                    .to_string(),
            ));
        }

        let policy_hash = read_policy_hash_for_paths(&paths).await?;
        let request_id = format!("req-{}", uuid::Uuid::new_v4());
        let timestamp = Utc::now().to_rfc3339();

        let stage = match normalized_channel.as_str() {
            CHANNEL_PLAN => "PLAN",
            CHANNEL_WORK => "WORK",
            CHANNEL_REVIEW => "REVIEW",
            CHANNEL_RISK => "REVIEW",
            _ => "PLAN",
        };
        let level =
            if normalized_channel == CHANNEL_RISK || normalized_risk_level == RISK_LEVEL_HIGH {
                "warning"
            } else {
                "info"
            };

        let runtime_event = RuntimeEvent {
            timestamp: timestamp.clone(),
            level: level.to_string(),
            stage: stage.to_string(),
            agent: from_agent_entity.id.clone(),
            workdir: key.clone(),
            work_id: normalized_work_id.clone(),
            operating_mode: runtime_mode.clone(),
            risk_level: normalized_risk_level.clone(),
            policy_hash: policy_hash.clone(),
            title: None,
            message: format!(
                "to={} channel={} summary={} required-action={}",
                to_agent_entity.id,
                normalized_channel,
                normalized_summary,
                normalized_required_action
            ),
            source: Some("agent-message".to_string()),
        };
        self.repository.append_event(&paths, &runtime_event).await?;

        append_metrics_event(
            &paths,
            json!({
                "eventType": "agent.message.received",
                "timestamp": timestamp,
                "requestId": request_id,
                "workdir": key,
                "workId": normalized_work_id,
                "fromAgent": from_agent_entity.id,
                "toAgent": to_agent_entity.id,
                "fromAgentInput": normalized_from_agent,
                "toAgentInput": normalized_to_agent,
                "channel": normalized_channel,
                "operatingMode": runtime_mode,
                "riskLevel": normalized_risk_level,
                "policyHash": policy_hash,
                "summary": normalized_summary,
                "requiredAction": normalized_required_action,
                "requiredApprover": normalized_required_approver,
                "dueBy": normalized_due_by,
            }),
            self.config.metrics_max_entries,
        )
        .await?;

        Ok(RuntimeAgentMessageResponse {
            ok: true,
            request_id,
            message: "에이전트 메시지를 수신하고 스키마 검증/기록했습니다.".to_string(),
        })
    }

    pub async fn agent_guidelines(
        &self,
        workdir: String,
    ) -> Result<RuntimeAgentGuidelinesResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let paths = self.repository.resolve_paths(normalized.clone());
        let docs_root = paths.company_dir.join("knowledge-base");
        let roles_path = docs_root.join("agents").join("roles");

        let mut roles = load_guideline_roles(&roles_path).await?;
        if roles.is_empty() {
            roles = default_guideline_roles();
        }

        Ok(RuntimeAgentGuidelinesResponse {
            workdir: normalized.to_string_lossy().to_string(),
            docs_root: docs_root.to_string_lossy().to_string(),
            org_levels: ORG_LEVELS
                .iter()
                .map(|value| (*value).to_string())
                .collect(),
            roles,
        })
    }

    pub async fn org_chart(
        &self,
        workdir: String,
    ) -> Result<RuntimeOrgChartResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let key = normalized.to_string_lossy().to_string();
        let paths = self.repository.resolve_paths(normalized.clone());
        let operating_mode = read_operating_mode_from_config(&paths).await?;
        let rules = load_approval_rules(&paths, &operating_mode).await?;
        let settings = self.repository.read_user_agents().await?;
        let agents = settings.workdirs.get(&key).cloned().unwrap_or_default();
        let response_rules = build_approval_rules(&rules);
        let reports_to_map = build_effective_reports_to_map(&agents);
        let org_level_by_id: HashMap<String, String> = agents
            .iter()
            .map(|agent| (agent.id.clone(), agent.org_level.clone()))
            .collect();

        let mut nodes: Vec<RuntimeOrgChartNodeItem> = agents
            .into_iter()
            .map(|agent| {
                let reports_to = reports_to_map
                    .get(&agent.id)
                    .and_then(|value| value.clone());
                let group_id = resolve_group_root_id(&agent.id, &reports_to_map);
                let team_id = resolve_team_lead_id(&agent.id, &reports_to_map, &org_level_by_id);

                let approvable_transitions = rules
                    .iter()
                    .filter(|rule| rule.required_org_levels.contains(&agent.org_level))
                    .map(|rule| build_transition_key(&rule.from_stage, &rule.to_stage))
                    .collect();

                RuntimeOrgChartNodeItem {
                    agent_id: agent.id,
                    display_name: agent.display_name,
                    agent_type: agent.r#type,
                    org_level: agent.org_level,
                    role_name: agent.role_name,
                    primary_goal: agent.primary_goal,
                    group_id,
                    team_id,
                    reports_to,
                    approvable_transitions,
                }
            })
            .collect();

        nodes.sort_by(|a, b| {
            org_level_priority(&a.org_level)
                .cmp(&org_level_priority(&b.org_level))
                .then(a.display_name.cmp(&b.display_name))
        });
        let groups = build_org_chart_groups(&nodes);

        Ok(RuntimeOrgChartResponse {
            workdir: key,
            generated_at: Utc::now().to_rfc3339(),
            operating_mode,
            org_levels: ORG_LEVELS
                .iter()
                .map(|value| (*value).to_string())
                .collect(),
            nodes,
            groups,
            approval_rules: response_rules,
        })
    }

    pub async fn validate_approval(
        &self,
        workdir: String,
        work_id: String,
        from_stage: String,
        to_stage: String,
        approver_agent_id: String,
        risk_level: Option<String>,
    ) -> Result<RuntimeApprovalValidateResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let key = normalized.to_string_lossy().to_string();
        let paths = self.repository.resolve_paths(normalized.clone());
        let operating_mode = read_operating_mode_from_config(&paths).await?;
        let rules = load_approval_rules(&paths, &operating_mode).await?;
        let normalized_risk_level = normalize_risk_level(risk_level)?;
        let normalized_work_id = normalize_agent_field(&work_id, "workId")?;
        let policy_hash = read_policy_hash_for_paths(&paths).await?;
        let normalized_from = normalize_stage_name(&from_stage)?;
        let normalized_to = normalize_stage_name(&to_stage)?;
        let normalized_approver_id = normalize_agent_field(&approver_agent_id, "approverAgentId")?;

        let Some(rule) = find_approval_rule(&rules, &normalized_from, &normalized_to) else {
            return Err(ApplicationError::Validation(format!(
                "지원하지 않는 전결 전환입니다: {} -> {}",
                normalized_from, normalized_to
            )));
        };

        let transition_key = build_transition_key(&normalized_from, &normalized_to);
        let settings = self.repository.read_user_agents().await?;
        let approver = settings
            .workdirs
            .get(&key)
            .and_then(|agents| {
                agents
                    .iter()
                    .find(|agent| agent.id == normalized_approver_id)
            })
            .cloned()
            .ok_or_else(|| {
                ApplicationError::NotFound(format!(
                    "승인 에이전트를 찾을 수 없습니다: {}",
                    normalized_approver_id
                ))
            })?;

        let required_levels: Vec<String> = rule
            .required_org_levels
            .iter()
            .map(|value| value.to_string())
            .collect();

        let approver_payload = RuntimeApprovalValidateApprover {
            agent_id: approver.id.clone(),
            display_name: approver.display_name.clone(),
            org_level: approver.org_level.clone(),
            role_name: approver.role_name.clone(),
        };

        if !required_levels.contains(&approver.org_level) {
            let response = RuntimeApprovalValidateResponse {
                ok: true,
                allowed: false,
                transition_key: transition_key.clone(),
                operating_mode: operating_mode.clone(),
                required_org_levels: required_levels.clone(),
                requires_user_approval: rule.requires_user_approval,
                approver: Some(approver_payload.clone()),
                reason: format!(
                    "전결 권한 불충분: 승인자 레벨={}, 필요 레벨={}",
                    approver.org_level,
                    required_levels.join("|")
                ),
            };

            if let Err(err) = append_metrics_event(
                &paths,
                json!({
                    "eventType": "approval.validated",
                    "timestamp": Utc::now().to_rfc3339(),
                    "workdir": key,
                    "workId": normalized_work_id,
                    "operatingMode": operating_mode,
                    "riskLevel": normalized_risk_level,
                    "policyHash": policy_hash,
                    "transitionKey": transition_key,
                    "fromStage": normalized_from,
                    "toStage": normalized_to,
                    "requiredOrgLevels": required_levels,
                    "requiresUserApproval": rule.requires_user_approval,
                    "allowed": false,
                    "approver": {
                        "agentId": approver_payload.agent_id,
                        "displayName": approver_payload.display_name,
                        "orgLevel": approver_payload.org_level,
                        "roleName": approver_payload.role_name,
                    },
                    "reason": response.reason,
                }),
                self.config.metrics_max_entries,
            )
            .await
            {
                error!("failed to append approval.validated metric event: {}", err);
            }

            return Ok(response);
        }

        let reason = if rule.requires_user_approval {
            "전결은 통과했지만 최종 사용자 승인도 필요합니다.".to_string()
        } else {
            format!(
                "전결 통과: {}({}) 승인 가능",
                approver.display_name, approver.role_name
            )
        };

        let response = RuntimeApprovalValidateResponse {
            ok: true,
            allowed: true,
            transition_key: transition_key.clone(),
            operating_mode: operating_mode.clone(),
            required_org_levels: required_levels.clone(),
            requires_user_approval: rule.requires_user_approval,
            approver: Some(approver_payload.clone()),
            reason,
        };

        if let Err(err) = append_metrics_event(
            &paths,
            json!({
                "eventType": "approval.validated",
                "timestamp": Utc::now().to_rfc3339(),
                "workdir": key,
                "workId": normalized_work_id,
                "operatingMode": operating_mode,
                "riskLevel": normalized_risk_level,
                "policyHash": policy_hash,
                "transitionKey": transition_key,
                "fromStage": normalized_from,
                "toStage": normalized_to,
                "requiredOrgLevels": required_levels,
                "requiresUserApproval": rule.requires_user_approval,
                "allowed": true,
                "approver": {
                    "agentId": approver_payload.agent_id,
                    "displayName": approver_payload.display_name,
                    "orgLevel": approver_payload.org_level,
                    "roleName": approver_payload.role_name,
                },
                "reason": response.reason,
            }),
            self.config.metrics_max_entries,
        )
        .await
        {
            error!("failed to append approval.validated metric event: {}", err);
        }

        Ok(response)
    }

    pub async fn record_user_approval(
        &self,
        workdir: String,
        work_id: String,
        transition_key: String,
        approved: bool,
        actor: String,
        note: Option<String>,
    ) -> Result<RuntimeUserApprovalResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let key = normalized.to_string_lossy().to_string();
        let paths = self.repository.resolve_paths(normalized.clone());
        let operating_mode = read_operating_mode_from_config(&paths).await?;
        let normalized_work_id = normalize_agent_field(&work_id, "workId")?;
        let normalized_transition_key = normalize_transition_key(&transition_key)?;
        let normalized_actor = normalize_agent_field(&actor, "actor")?;
        if normalized_transition_key != TRANSITION_COMPOUND_TO_CYCLE_END {
            return Err(ApplicationError::Validation(format!(
                "사용자 최종 승인은 {} 전환에만 허용됩니다.",
                TRANSITION_COMPOUND_TO_CYCLE_END
            )));
        }

        let policy_hash = read_policy_hash_for_paths(&paths).await?;
        let normalized_note = normalize_optional_note(note)?;
        let timestamp = Utc::now().to_rfc3339();
        let request_id = format!("req-{}", uuid::Uuid::new_v4());
        let status = if approved { "approved" } else { "rejected" };
        let note_suffix = normalized_note
            .as_ref()
            .map(|value| format!(" note={value}"))
            .unwrap_or_default();

        let runtime_event = RuntimeEvent {
            timestamp: timestamp.clone(),
            level: if approved {
                "info".to_string()
            } else {
                "warning".to_string()
            },
            stage: "APPROVAL".to_string(),
            agent: normalized_actor.clone(),
            workdir: key.clone(),
            work_id: normalized_work_id.clone(),
            operating_mode: operating_mode.clone(),
            risk_level: RISK_LEVEL_HIGH.to_string(),
            policy_hash: policy_hash.clone(),
            title: None,
            message: format!(
                "user {} transition {}.{}",
                status, normalized_transition_key, note_suffix
            ),
            source: Some("user-approval".to_string()),
        };
        self.repository.append_event(&paths, &runtime_event).await?;

        append_metrics_event(
            &paths,
            json!({
                "eventType": "approval.user-confirmed",
                "timestamp": timestamp,
                "requestId": request_id,
                "workdir": key,
                "workId": normalized_work_id,
                "operatingMode": operating_mode,
                "riskLevel": RISK_LEVEL_HIGH,
                "policyHash": policy_hash,
                "transitionKey": normalized_transition_key,
                "approved": approved,
                "actor": normalized_actor,
                "note": normalized_note,
            }),
            self.config.metrics_max_entries,
        )
        .await?;

        // 승인 이벤트가 기록됐으므로 루프를 즉시 깨운다.
        if let Some(wakeup) = self.loop_wakeups.lock().await.get(&key) {
            wakeup.notify_one();
        }

        Ok(RuntimeUserApprovalResponse {
            ok: true,
            request_id,
            transition_key: TRANSITION_COMPOUND_TO_CYCLE_END.to_string(),
            message: if approved {
                "사용자 최종 승인을 기록했습니다.".to_string()
            } else {
                "사용자 최종 거절을 기록했습니다.".to_string()
            },
        })
    }

    pub async fn list_agents(
        &self,
        workdir: String,
    ) -> Result<Vec<RuntimeUserAgent>, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let key = normalized.to_string_lossy().to_string();
        let settings = self.repository.read_user_agents().await?;
        let mut agents = settings.workdirs.get(&key).cloned().unwrap_or_default();
        let reports_to_map = build_effective_reports_to_map(&agents);
        for agent in &mut agents {
            agent.reports_to = reports_to_map
                .get(&agent.id)
                .and_then(|value| value.clone());
        }

        Ok(agents)
    }

    pub async fn agent_layout(
        &self,
        workdir: String,
    ) -> Result<RuntimeUserLayout, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let key = normalized.to_string_lossy().to_string();
        let settings = self.repository.read_user_agents().await?;

        Ok(settings.layouts.get(&key).cloned().unwrap_or_default())
    }

    pub async fn save_agent_layout(
        &self,
        workdir: String,
        layout: RuntimeUserLayout,
    ) -> Result<RuntimeUserLayout, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let key = normalized.to_string_lossy().to_string();
        let mut settings = self.repository.read_user_agents().await?;
        settings.layouts.insert(key, layout.clone());
        self.repository.write_user_agents(&settings).await?;
        Ok(layout)
    }

    pub async fn create_agent(
        &self,
        input: CreateAgentInput,
    ) -> Result<RuntimeUserAgent, ApplicationError> {
        let CreateAgentInput {
            workdir,
            agent_type,
            display_name,
            persona_summary,
            org_level,
            role_name,
            primary_goal,
            reports_to,
            tone,
            strengths,
            limitations,
            primary_kpis,
            model_override,
            domain,
        } = input;
        let normalized = normalize_workdir(&workdir)?;
        let key = normalized.to_string_lossy().to_string();
        let normalized_org_level = normalize_org_level(&org_level)?;
        let normalized_reports_to = normalize_optional_agent_reference(reports_to, "reportsTo")?;

        let mut agent = RuntimeUserAgent {
            id: uuid::Uuid::new_v4().to_string(),
            r#type: normalize_agent_type(&agent_type)?,
            display_name: normalize_agent_field(&display_name, "displayName")?,
            persona_summary: normalize_agent_field(&persona_summary, "personaSummary")?,
            org_level: normalized_org_level,
            role_name: normalize_agent_field(&role_name, "roleName")?,
            primary_goal: normalize_agent_field(&primary_goal, "primaryGoal")?,
            reports_to: normalized_reports_to,
            created_at: Utc::now().to_rfc3339(),
            tone: normalize_optional_string(tone),
            strengths,
            limitations,
            primary_kpis,
            model_override: model_override.filter(|m| !m.trim().is_empty()),
            domain: domain.filter(|d| !d.trim().is_empty()),
        };

        let mut settings = self.repository.read_user_agents().await?;
        let bucket = settings.workdirs.entry(key.clone()).or_default();
        let mut next_bucket = bucket.clone();
        next_bucket.retain(|item| item.id != agent.id);
        if agent.org_level != "orchestrator"
            && agent.org_level != "chief"
            && agent.reports_to.is_none()
        {
            agent.reports_to =
                default_parent_for_org_level(&next_bucket, &agent.id, &agent.org_level);
            if agent.reports_to.is_none() {
                return Err(ApplicationError::Validation(format!(
                    "{} 생성에는 reportsTo가 필요합니다. orchestrator 에이전트를 먼저 생성하거나 reportsTo를 지정해 주세요.",
                    agent.org_level
                )));
            }
        }
        next_bucket.insert(0, agent.clone());
        validate_agent_topology(&next_bucket)?;
        let paths = self.repository.resolve_paths(normalized.clone());
        let docs_changed = sync_agent_knowledge_docs(&paths, &agent).await?;
        *bucket = next_bucket;
        self.repository.write_user_agents(&settings).await?;
        if docs_changed {
            self.trigger_rag_reindex_for_domain(normalized.clone(), Some("agents"));
        }
        self.broadcast_org_chart_message(&key).await;

        Ok(agent)
    }

    pub async fn update_agent(
        &self,
        input: UpdateAgentInput,
    ) -> Result<RuntimeUserAgent, ApplicationError> {
        let UpdateAgentInput {
            workdir,
            agent_id,
            agent_type,
            display_name,
            persona_summary,
            org_level,
            role_name,
            primary_goal,
            reports_to,
            tone,
            strengths,
            limitations,
            primary_kpis,
            model_override,
            domain,
        } = input;
        let normalized = normalize_workdir(&workdir)?;
        let key = normalized.to_string_lossy().to_string();
        let normalized_id = normalize_agent_field(&agent_id, "agentId")?;

        let mut settings = self.repository.read_user_agents().await?;
        let Some(bucket) = settings.workdirs.get_mut(&key) else {
            return Err(ApplicationError::NotFound(format!(
                "에이전트를 찾을 수 없습니다: {}",
                normalized_id
            )));
        };

        let Some(index) = bucket.iter().position(|item| item.id == normalized_id) else {
            return Err(ApplicationError::NotFound(format!(
                "에이전트를 찾을 수 없습니다: {}",
                normalized_id
            )));
        };

        if let Some(value) = agent_type {
            bucket[index].r#type = normalize_agent_type(&value)?;
        }
        if let Some(value) = display_name {
            bucket[index].display_name = normalize_agent_field(&value, "displayName")?;
        }
        if let Some(value) = persona_summary {
            bucket[index].persona_summary = normalize_agent_field(&value, "personaSummary")?;
        }
        if let Some(value) = org_level {
            let next_level = normalize_org_level(&value)?;
            let is_orch =
                bucket[index].org_level == "orchestrator" || bucket[index].org_level == "chief";
            let next_is_orch = next_level == "orchestrator" || next_level == "chief";
            if is_orch && !next_is_orch {
                let orch_count = bucket
                    .iter()
                    .filter(|agent| agent.org_level == "orchestrator" || agent.org_level == "chief")
                    .count();
                if orch_count <= 1 {
                    return Err(ApplicationError::Validation(
                        "최소 1명의 orchestrator는 고정 운영되어야 하므로 orgLevel을 변경할 수 없습니다."
                            .to_string(),
                    ));
                }
            }
            bucket[index].org_level = next_level;
        }
        if let Some(value) = role_name {
            bucket[index].role_name = normalize_agent_field(&value, "roleName")?;
        }
        if let Some(value) = primary_goal {
            bucket[index].primary_goal = normalize_agent_field(&value, "primaryGoal")?;
        }
        if let Some(value) = reports_to {
            bucket[index].reports_to = normalize_optional_agent_reference(value, "reportsTo")?;
        }
        if let Some(value) = tone {
            bucket[index].tone = normalize_optional_string(Some(value));
        }
        if let Some(value) = strengths {
            bucket[index].strengths = value;
        }
        if let Some(value) = limitations {
            bucket[index].limitations = value;
        }
        if let Some(value) = primary_kpis {
            bucket[index].primary_kpis = value;
        }
        // Phase 59: update model_override if provided
        if let Some(value) = model_override {
            bucket[index].model_override = if value.trim().is_empty() {
                None
            } else {
                Some(value)
            };
        }
        // P4: update domain if provided
        if let Some(value) = domain {
            bucket[index].domain = if value.trim().is_empty() {
                None
            } else {
                Some(value)
            };
        }
        let is_orch_level =
            bucket[index].org_level == "orchestrator" || bucket[index].org_level == "chief";
        if is_orch_level {
            bucket[index].reports_to = None;
        } else if bucket[index].reports_to.is_none() {
            let fallback_parent = {
                let target = &bucket[index];
                default_parent_for_org_level(bucket, &target.id, &target.org_level)
            };
            if let Some(parent_id) = fallback_parent {
                bucket[index].reports_to = Some(parent_id);
            } else {
                return Err(ApplicationError::Validation(format!(
                    "{}(orgLevel={}) 업데이트에는 reportsTo가 필요합니다. orchestrator 에이전트를 먼저 생성하거나 reportsTo를 지정해 주세요.",
                    bucket[index].display_name, bucket[index].org_level
                )));
            }
        }

        validate_agent_topology(bucket)?;

        let updated = bucket[index].clone();
        let paths = self.repository.resolve_paths(normalized.clone());
        let docs_changed = sync_agent_knowledge_docs(&paths, &updated).await?;
        self.repository.write_user_agents(&settings).await?;
        if docs_changed {
            self.trigger_rag_reindex_for_domain(normalized.clone(), Some("agents"));
        }
        self.broadcast_org_chart_message(&key).await;
        Ok(updated)
    }

    pub async fn delete_agent(
        &self,
        workdir: String,
        agent_id: String,
    ) -> Result<(), ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let key = normalized.to_string_lossy().to_string();
        let normalized_id = normalize_agent_field(&agent_id, "agentId")?;

        let mut settings = self.repository.read_user_agents().await?;
        let Some(bucket) = settings.workdirs.get_mut(&key) else {
            return Err(ApplicationError::NotFound(format!(
                "에이전트를 찾을 수 없습니다: {}",
                normalized_id
            )));
        };

        let Some(index) = bucket.iter().position(|item| item.id == normalized_id) else {
            return Err(ApplicationError::NotFound(format!(
                "에이전트를 찾을 수 없습니다: {}",
                normalized_id
            )));
        };
        let is_orch =
            bucket[index].org_level == "orchestrator" || bucket[index].org_level == "chief";
        if is_orch {
            let orch_count = bucket
                .iter()
                .filter(|agent| agent.org_level == "orchestrator" || agent.org_level == "chief")
                .count();
            if orch_count <= 1 {
                return Err(ApplicationError::Validation(
                    "최소 1명의 orchestrator는 고정 운영되어야 하므로 삭제할 수 없습니다."
                        .to_string(),
                ));
            }
        }
        let removed = bucket.remove(index);
        let parent_level_by_id: HashMap<String, String> = bucket
            .iter()
            .map(|agent| (agent.id.clone(), agent.org_level.clone()))
            .collect();
        let fallback_orchestrator_parent = sorted_agent_refs(bucket)
            .into_iter()
            .find(|agent| agent.org_level == "orchestrator" || agent.org_level == "chief")
            .map(|agent| agent.id.clone());

        for child in bucket.iter_mut() {
            let reports_to = child.reports_to.as_deref();
            if reports_to != Some(removed.id.as_str()) {
                continue;
            }

            let inherited_parent = removed.reports_to.as_ref().and_then(|parent_id| {
                let parent_level = parent_level_by_id.get(parent_id)?;
                can_report_to(child.org_level.as_str(), parent_level.as_str())
                    .then_some(parent_id.clone())
            });
            let fallback_parent = match child.org_level.as_str() {
                "orchestrator" | "chief" => None,
                _ => fallback_orchestrator_parent
                    .clone()
                    .filter(|id| id != &child.id),
            };
            child.reports_to = inherited_parent.or(fallback_parent);
        }

        validate_agent_topology(bucket)?;

        if bucket.is_empty() {
            settings.workdirs.remove(&key);
        }

        if let Some(layout) = settings.layouts.get_mut(&key) {
            layout.positions.remove(&normalized_id);
            layout.sizes.remove(&normalized_id);
        }

        self.repository.write_user_agents(&settings).await?;
        self.broadcast_org_chart_message(&key).await;
        Ok(())
    }

    async fn load_directive_preparation_context(
        &self,
        normalized: &Path,
    ) -> (Vec<String>, Option<project_analyzer::ProjectContext>) {
        let file_candidates = scan_workdir_file_candidates(normalized).await;
        let project_context = match project_analyzer::load_project_context(normalized).await {
            Some(context) => Some(context),
            None => {
                let analyzed = project_analyzer::analyze_project(normalized).await;
                let _ = project_analyzer::save_project_context(normalized, &analyzed).await;
                Some(analyzed)
            }
        };

        (file_candidates, project_context)
    }

    pub async fn draft_directive(
        &self,
        workdir: String,
        instruction: String,
        operating_mode: Option<String>,
        risk_level: Option<String>,
    ) -> Result<RuntimeDirectiveDraftResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        if !self.repository.workspace_exists(&normalized).await {
            return Err(ApplicationError::Validation(
                "워크스페이스가 초기화되지 않았습니다. 먼저 Runtime 초기화를 실행해 주세요."
                    .to_string(),
            ));
        }

        let paths = self.repository.resolve_paths(normalized.clone());
        let raw_instruction = normalize_agent_field(&instruction, "instruction")?;
        let task_title = build_task_title_from_instruction(&raw_instruction);

        let operating_mode_from_runtime = read_operating_mode_from_config(&paths).await?;
        if let Some(requested_mode) = operating_mode {
            let normalized_mode = normalize_operating_mode(&requested_mode)?;
            if normalized_mode != operating_mode_from_runtime {
                return Err(ApplicationError::Validation(format!(
                    "operatingMode 불일치: runtime={}, directive={}",
                    operating_mode_from_runtime, normalized_mode
                )));
            }
        }

        let normalized_risk_level = normalize_risk_level(risk_level)?;
        let parsed_fields = parse_directive_structured_fields(&raw_instruction, &task_title);
        let needs_auto_fill = validate_required_structured_fields(&parsed_fields).is_err();
        let (file_candidates, project_context) = if needs_auto_fill {
            self.load_directive_preparation_context(&normalized).await
        } else {
            (Vec::new(), None)
        };
        let prepared = prepare_directive_instruction_from_fields(
            &raw_instruction,
            &normalized_risk_level,
            parsed_fields,
            &file_candidates,
            project_context.as_ref(),
            false,
        )?;
        let estimated_minutes = estimate_draft_minutes(
            &normalized_risk_level,
            &prepared.structured_fields.target_files,
            &prepared.structured_fields.verification_commands,
        );
        let preview_summary = Some(format!(
            "예상 소요 {}분 · 수정 범위 {}개 · 검증 명령 {}개",
            estimated_minutes,
            prepared.structured_fields.target_files.len(),
            prepared.structured_fields.verification_commands.len()
        ));

        // Phase 18: 과거 유사 에피소드 기반 복잡도 추정
        let workdir_path_for_est = std::path::Path::new(&normalized);
        let complexity =
            experience_store::estimate_directive_complexity(workdir_path_for_est, &raw_instruction)
                .await;
        let (estimated_cycles, similar_episodes_count, similar_failure_rate) =
            if complexity.similar_episodes_count > 0 {
                (
                    Some(complexity.estimated_cycles),
                    Some(complexity.similar_episodes_count),
                    Some(complexity.similar_failure_rate),
                )
            } else {
                (None, None, None)
            };
        let has_target_files = !prepared.structured_fields.target_files.is_empty();
        let has_verification_commands =
            !prepared.structured_fields.verification_commands.is_empty();

        Ok(RuntimeDirectiveDraftResponse {
            ok: true,
            source_instruction: raw_instruction,
            draft_instruction: prepared.normalized_instruction,
            goal: prepared.structured_fields.goal,
            target_files: prepared.structured_fields.target_files,
            verification_commands: prepared.structured_fields.verification_commands,
            non_goals: prepared.structured_fields.non_goals,
            preview_summary,
            estimated_minutes: Some(estimated_minutes),
            checklist_items: vec![
                if !has_target_files {
                    "Scope(targetFiles)가 비어 있어 자유 형식 directive로 유지합니다.".to_string()
                } else {
                    "Scope(targetFiles) 경로를 확인했습니다.".to_string()
                },
                if !has_verification_commands {
                    "Verification commands가 비어 있어 실행 단계에서 직접 선택할 수 있습니다."
                        .to_string()
                } else {
                    "Verification commands를 실행 가능한 명령으로 확인했습니다.".to_string()
                },
            ],
            notices: prepared.notices,
            estimated_cycles,
            similar_episodes_count,
            similar_failure_rate,
        })
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn submit_directive(
        &self,
        workdir: String,
        issued_by: String,
        instruction: String,
        priority: String,
        operating_mode: Option<String>,
        risk_level: String,
        target_chiefs: Vec<String>,
        due_by: Option<String>,
    ) -> Result<RuntimeDirectiveResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        if !self.repository.workspace_exists(&normalized).await {
            return Err(ApplicationError::Validation(
                "워크스페이스가 초기화되지 않았습니다. 먼저 Runtime 초기화를 실행해 주세요."
                    .to_string(),
            ));
        }

        let workdir_key = normalized.to_string_lossy().to_string();
        let paths = self.repository.resolve_paths(normalized.clone());
        let raw_instruction = normalize_agent_field(&instruction, "instruction")?;
        let mut directives = read_directive_records_for_paths(&paths).await?;
        let initial_task_title = build_task_title_from_instruction(&raw_instruction);
        if is_follow_up_instruction(&raw_instruction)
            && !parse_follow_up_repeat_confirmation(&raw_instruction)
            && let Some(repeated_directive_id) = find_repeated_follow_up_directive_id(
                &directives,
                &raw_instruction,
                &initial_task_title,
            )
        {
            return Err(ApplicationError::Validation(format!(
                "유사 follow-up directive 반복 감지: {}. 자동 생성은 중단합니다. 계속하려면 instruction에 `confirmRepeat: true`를 추가해 다시 제출해 주세요.",
                repeated_directive_id
            )));
        }

        let follow_up_policy_repeat = is_policy_repetition_follow_up_instruction(&raw_instruction);
        let parsed_fields =
            parse_directive_structured_fields(&raw_instruction, &initial_task_title);
        let normalized_risk_level = normalize_risk_level(Some(risk_level))?;
        let needs_auto_fill = validate_required_structured_fields(&parsed_fields).is_err();
        let (file_candidates, project_context) = if needs_auto_fill {
            self.load_directive_preparation_context(&normalized).await
        } else {
            (Vec::new(), None)
        };
        let prepared = prepare_directive_instruction_from_fields(
            &raw_instruction,
            &normalized_risk_level,
            parsed_fields,
            &file_candidates,
            project_context.as_ref(),
            follow_up_policy_repeat,
        )?;
        let normalized_instruction = prepared.normalized_instruction;
        let structured_fields = prepared.structured_fields;
        let task_title = if follow_up_policy_repeat {
            truncate_with_ellipsis(&format!("기능개발 전환: {}", initial_task_title), 120)
        } else {
            initial_task_title.clone()
        };
        let directive_dod = build_directive_based_dod(&structured_fields, follow_up_policy_repeat);
        let structured_fields_for_record =
            (!structured_fields.is_empty()).then_some(structured_fields.clone());
        let normalized_priority = normalize_priority(&priority)?;
        let normalized_issued_by = normalize_agent_field(&issued_by, "issuedBy")?;
        let operating_mode_from_runtime = read_operating_mode_from_config(&paths).await?;
        if let Some(requested_mode) = operating_mode {
            let normalized_mode = normalize_operating_mode(&requested_mode)?;
            if normalized_mode != operating_mode_from_runtime {
                return Err(ApplicationError::Validation(format!(
                    "operatingMode 불일치: runtime={}, directive={}",
                    operating_mode_from_runtime, normalized_mode
                )));
            }
        }

        let normalized_due_by = match due_by {
            Some(value) => normalize_due_by(&value)?,
            None => (Utc::now() + chrono::Duration::hours(24)).to_rfc3339(),
        };
        let settings = self.repository.read_user_agents().await?;
        let agents = settings
            .workdirs
            .get(workdir_key.as_str())
            .cloned()
            .unwrap_or_default();
        if agents.is_empty() {
            return Err(ApplicationError::Validation(
                "현재 workdir에 등록된 에이전트가 없습니다. 에이전트를 먼저 생성해 주세요."
                    .to_string(),
            ));
        }

        let routed_chiefs =
            resolve_directive_target_chiefs(&agents, &target_chiefs, &normalized_instruction)?;

        let directive_id = format!("directive-{}", uuid::Uuid::new_v4());
        let request_id = format!("req-{}", uuid::Uuid::new_v4());
        let now = Utc::now().to_rfc3339();
        directives.insert(
            0,
            DirectiveRecord {
                directive_id: directive_id.clone(),
                workdir: workdir_key.clone(),
                issued_by: normalized_issued_by.clone(),
                instruction: normalized_instruction.clone(),
                structured_fields: structured_fields_for_record.clone(),
                priority: normalized_priority.clone(),
                operating_mode: operating_mode_from_runtime.clone(),
                risk_level: normalized_risk_level.clone(),
                status: DIRECTIVE_STATUS_SUBMITTED.to_string(),
                target_chiefs: routed_chiefs.iter().map(|item| item.id.clone()).collect(),
                due_by: normalized_due_by.clone(),
                created_at: now.clone(),
                updated_at: now.clone(),
            },
        );
        write_directive_records_for_paths(&paths, &directives).await?;

        let policy_hash = read_policy_hash_for_paths(&paths).await?;
        let runtime_settings =
            normalize_runtime_user_settings(self.repository.read_user_settings().await?);
        let directive_auto_approve = runtime_settings.execution.directive_auto_approve;
        let submitted_event = RuntimeEvent {
            timestamp: now.clone(),
            level: "info".to_string(),
            stage: "DIRECTIVE".to_string(),
            agent: normalized_issued_by.clone(),
            workdir: workdir_key.clone(),
            work_id: directive_id.clone(),
            operating_mode: operating_mode_from_runtime.clone(),
            risk_level: normalized_risk_level.clone(),
            policy_hash: policy_hash.clone(),
            title: Some(task_title.clone()),
            message: "CEO directive submitted".to_string(),
            source: Some("directive.submitted".to_string()),
        };
        self.repository
            .append_event(&paths, &submitted_event)
            .await?;
        append_metrics_event(
            &paths,
            json!({
                "eventType": "directive.submitted",
                "timestamp": now.clone(),
                "workdir": workdir_key.clone(),
                "directiveId": directive_id.clone(),
                "requestId": request_id.clone(),
                "actorType": "ceo-user",
                "actorId": normalized_issued_by.clone(),
                "instruction": normalized_instruction.clone(),
                "priority": normalized_priority.clone(),
                "operatingMode": operating_mode_from_runtime.clone(),
                "riskLevel": normalized_risk_level.clone(),
                "policyHash": policy_hash.clone(),
            }),
            self.config.metrics_max_entries,
        )
        .await?;
        self.push_directive_message(
            &workdir_key,
            &directive_id,
            DIRECTIVE_STATUS_SUBMITTED,
            "directive.submitted",
            "CEO 지시를 등록했습니다.",
        );

        let mut tasks = self.repository.read_tasks(&paths).await?;
        let reports_to_map = build_effective_reports_to_map(&agents);
        for (index, chief) in routed_chiefs.iter().enumerate() {
            let timestamp_suffix = work_id_timestamp_suffix();
            let work_id = format!(
                "work-{}-{}-{}",
                directive_id.chars().skip(10).take(8).collect::<String>(),
                index + 1,
                timestamp_suffix
            );
            tasks.push(WorkTask {
                work_id: work_id.clone(),
                title: task_title.clone(),
                dod: directive_dod.clone(),
                goal: structured_fields.goal.clone(),
                target_files: structured_fields.target_files.clone(),
                verification_commands: structured_fields.verification_commands.clone(),
                non_goals: structured_fields.non_goals.clone(),
                work_execution_mode: structured_fields.work_execution_mode.clone(),
                assignee: chief.id.clone(),
                status: "pending".to_string(),
                directive_id: Some(directive_id.clone()),
                risk_level: Some(normalized_risk_level.clone()),
                due_by: Some(normalized_due_by.clone()),
                execution_mode: None,
            });

            // Layer 4: 프롬프트 진화 — 새 work_id에 genome 할당 (비차단)
            {
                let evo_workdir = workdir_key.clone();
                let evo_work_id = work_id.clone();
                let evo_self = self.clone();
                tokio::spawn(async move {
                    let _ = evo_self
                        .select_prompt_genome(&evo_workdir, &evo_work_id)
                        .await;
                });
            }

            let chief_group_id = resolve_group_root_id(&chief.id, &reports_to_map);
            let routed_event = RuntimeEvent {
                timestamp: Utc::now().to_rfc3339(),
                level: "info".to_string(),
                stage: "DIRECTIVE".to_string(),
                agent: chief.id.clone(),
                workdir: workdir_key.clone(),
                work_id: work_id.clone(),
                operating_mode: operating_mode_from_runtime.clone(),
                risk_level: normalized_risk_level.clone(),
                policy_hash: policy_hash.clone(),
                title: Some(task_title.clone()),
                message: format!("directive routed to chief {}", chief.display_name),
                source: Some("directive.routed".to_string()),
            };
            self.repository.append_event(&paths, &routed_event).await?;
            append_metrics_event(
                &paths,
                json!({
                    "eventType": "directive.routed",
                    "timestamp": routed_event.timestamp,
                    "workdir": workdir_key.clone(),
                    "directiveId": directive_id.clone(),
                    "workId": work_id.clone(),
                    "requestId": request_id.clone(),
                    "actorType": "system",
                    "actorId": "orchestrator",
                    "targetChief": chief.id.clone(),
                    "chiefGroupId": chief_group_id,
                    "operatingMode": operating_mode_from_runtime.clone(),
                    "riskLevel": normalized_risk_level.clone(),
                    "policyHash": policy_hash.clone(),
                }),
                self.config.metrics_max_entries,
            )
            .await?;
            if directive_auto_approve {
                append_auto_approval_events(
                    &paths,
                    &workdir_key,
                    &directive_id,
                    &work_id,
                    &operating_mode_from_runtime,
                    &normalized_risk_level,
                    &policy_hash,
                    &chief.id,
                    &normalized_issued_by,
                    self.config.metrics_max_entries,
                )
                .await?;
            }
        }
        write_tasks_with_merge(&self.repository, &paths, &tasks).await?;
        // 새 task가 등록됐으므로 루프를 즉시 깨운다.
        if let Some(wakeup) = self.loop_wakeups.lock().await.get(&workdir_key) {
            wakeup.notify_one();
        }

        if let Some(item) = directives
            .iter_mut()
            .find(|item| item.directive_id == directive_id)
        {
            item.status = DIRECTIVE_STATUS_ROUTED.to_string();
            item.updated_at = Utc::now().to_rfc3339();
        }
        write_directive_records_for_paths(&paths, &directives).await?;
        self.push_directive_message(
            &workdir_key,
            &directive_id,
            DIRECTIVE_STATUS_ROUTED,
            "directive.routed",
            "Chief 라우팅 및 work-order 생성을 완료했습니다.",
        );

        let _ = self.start(workdir_key.clone()).await?;

        let mut reconciled_groups = HashSet::<String>::new();
        for chief in routed_chiefs {
            let chief_group_id = resolve_group_root_id(&chief.id, &reports_to_map);
            if !reconciled_groups.insert(chief_group_id.clone()) {
                continue;
            }
            let _ = self
                .reconcile_scaling(
                    workdir_key.clone(),
                    Some(chief_group_id),
                    Some("directive-submitted".to_string()),
                )
                .await;
        }

        // Phase 54: Pre-directive complexity gate — compute warning before returning
        let complexity_warning = estimate_directive_complexity(&raw_instruction);

        Ok(RuntimeDirectiveResponse {
            ok: true,
            directive_id,
            status: DIRECTIVE_STATUS_ROUTED.to_string(),
            request_id,
            message: "CEO 지시를 등록하고 chief 라우팅을 시작했습니다.".to_string(),
            complexity_warning,
        })
    }

    pub async fn scaling_policy(
        &self,
        workdir: String,
    ) -> Result<RuntimeScalingPolicyResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let key = normalized.to_string_lossy().to_string();
        let paths = self.repository.resolve_paths(normalized);
        let operating_mode = read_operating_mode_from_config(&paths).await?;
        let policy = read_scaling_policy_for_paths(&paths, &operating_mode).await?;

        Ok(RuntimeScalingPolicyResponse {
            workdir: key,
            policy,
        })
    }

    pub async fn save_scaling_policy(
        &self,
        workdir: String,
        min_members: u32,
        max_members: u32,
        target_throughput_per_member: u32,
        evaluation_interval_sec: u64,
        cooldown_sec: u64,
    ) -> Result<RuntimeScalingPolicySaveResponse, ApplicationError> {
        if max_members < min_members {
            return Err(ApplicationError::Validation(
                "maxMembers는 minMembers 이상이어야 합니다.".to_string(),
            ));
        }
        if target_throughput_per_member < 1 {
            return Err(ApplicationError::Validation(
                "targetThroughputPerMember는 1 이상이어야 합니다.".to_string(),
            ));
        }
        if evaluation_interval_sec < 10 {
            return Err(ApplicationError::Validation(
                "evaluationIntervalSec는 10 이상이어야 합니다.".to_string(),
            ));
        }
        if cooldown_sec < 60 {
            return Err(ApplicationError::Validation(
                "cooldownSec는 60 이상이어야 합니다.".to_string(),
            ));
        }

        let normalized = normalize_workdir(&workdir)?;
        let key = normalized.to_string_lossy().to_string();
        let paths = self.repository.resolve_paths(normalized);
        let policy = RuntimeScalingPolicyItem {
            min_members,
            max_members,
            target_throughput_per_member,
            evaluation_interval_sec,
            cooldown_sec,
        };
        write_scaling_policy_for_paths(&paths, &policy).await?;

        let request_id = format!("req-{}", uuid::Uuid::new_v4());
        let now = Utc::now().to_rfc3339();
        append_scaling_log_event(
            &paths,
            json!({
                "eventType": "scaling.policy.saved",
                "timestamp": now.clone(),
                "workdir": key.clone(),
                "requestId": request_id.clone(),
                "policy": policy,
            }),
            self.config.metrics_max_entries,
        )
        .await?;
        let status_workdir = key.clone();
        self.push_scaling_message(
            RuntimeScalingSocketPayload {
                workdir: key.clone(),
                chief_group_id: "all".to_string(),
                state: CAPACITY_CONTROLLER_EVALUATE.to_string(),
                event_type: "scaling.policy.saved".to_string(),
                reason: "policy-updated".to_string(),
                timestamp: now,
                decisions: vec![],
                status: RuntimeScalingStatusResponse {
                    workdir: status_workdir,
                    chief_group_id: "all".to_string(),
                    queue_depth: 0,
                    in_progress_work_orders: 0,
                    risk_high_count: 0,
                    lead: RuntimeScalingLeadStatus {
                        required: false,
                        active: false,
                    },
                    members: RuntimeScalingMembersStatus {
                        desired: 0,
                        active: 0,
                        draining: 0,
                    },
                    controller_state: CAPACITY_CONTROLLER_EVALUATE.to_string(),
                    last_evaluated_at: None,
                },
            },
            Some(&key),
        );

        Ok(RuntimeScalingPolicySaveResponse {
            ok: true,
            request_id,
            message: "역할 탄력 정책을 저장했습니다.".to_string(),
        })
    }

    pub async fn scaling_status(
        &self,
        workdir: String,
        chief_group_id: Option<String>,
    ) -> Result<RuntimeScalingStatusResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let key = normalized.to_string_lossy().to_string();
        let paths = self.repository.resolve_paths(normalized);
        let operating_mode = read_operating_mode_from_config(&paths).await?;
        let policy = read_scaling_policy_for_paths(&paths, &operating_mode).await?;
        let controller_state = read_capacity_controller_state_for_paths(&paths).await?;
        let settings = self.repository.read_user_agents().await?;
        let agents = settings.workdirs.get(&key).cloned().unwrap_or_default();
        let tasks = self.repository.read_tasks(&paths).await?;
        let target_group = chief_group_id
            .and_then(|value| {
                let trimmed = value.trim().to_string();
                (!trimmed.is_empty()).then_some(trimmed)
            })
            .or_else(|| first_chief_group_id(&agents));

        let Some(target_group_id) = target_group else {
            return Err(ApplicationError::Validation(
                "chief 그룹을 찾을 수 없습니다. chief 에이전트를 먼저 생성해 주세요.".to_string(),
            ));
        };
        let stats_map =
            compute_capacity_group_stats(&agents, &tasks, &controller_state.draining_members);
        let status = build_scaling_status_response(
            &key,
            &target_group_id,
            stats_map.get(target_group_id.as_str()),
            &controller_state,
            &policy,
        );
        Ok(status)
    }

    pub async fn reconcile_scaling(
        &self,
        workdir: String,
        chief_group_id: Option<String>,
        reason: Option<String>,
    ) -> Result<RuntimeScalingReconcileResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let key = normalized.to_string_lossy().to_string();
        let paths = self.repository.resolve_paths(normalized);
        let operating_mode = read_operating_mode_from_config(&paths).await?;
        let policy = read_scaling_policy_for_paths(&paths, &operating_mode).await?;
        let mut controller_state = read_capacity_controller_state_for_paths(&paths).await?;
        let reconcile_reason = reason
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| "manual-reconcile".to_string());
        let settings = self.repository.read_user_agents().await?;
        let mut agents = settings.workdirs.get(&key).cloned().unwrap_or_default();
        if agents.is_empty() {
            return Err(ApplicationError::Validation(
                "스케일링 대상 에이전트가 없습니다. 에이전트를 먼저 생성해 주세요.".to_string(),
            ));
        }
        let tasks = self.repository.read_tasks(&paths).await?;
        let stats_map =
            compute_capacity_group_stats(&agents, &tasks, &controller_state.draining_members);
        let target_group = chief_group_id
            .and_then(|value| {
                let trimmed = value.trim().to_string();
                (!trimmed.is_empty()).then_some(trimmed)
            })
            .or_else(|| first_chief_group_id(&agents));
        let Some(target_group_id) = target_group else {
            return Err(ApplicationError::Validation(
                "chief 그룹을 찾을 수 없습니다. chief 에이전트를 먼저 생성해 주세요.".to_string(),
            ));
        };

        let target_stats = stats_map
            .get(target_group_id.as_str())
            .cloned()
            .ok_or_else(|| {
                ApplicationError::NotFound(format!(
                    "스케일링 그룹을 찾을 수 없습니다: {}",
                    target_group_id
                ))
            })?;
        let request_id = format!("req-{}", uuid::Uuid::new_v4());
        let evaluate_at = Utc::now().to_rfc3339();
        controller_state.phase = CAPACITY_CONTROLLER_EVALUATE.to_string();
        controller_state.last_evaluated_at = Some(evaluate_at.clone());

        let mut planned = build_reconcile_decisions(&target_stats, &policy);
        let evaluate_payload_decisions: Vec<RuntimeScalingDecisionItem> = planned
            .iter()
            .map(|item| RuntimeScalingDecisionItem {
                role_type: item.role_type.clone(),
                action: item.action.clone(),
                delta: item.delta as i32,
                reason: item.reason.clone(),
            })
            .collect();
        let evaluated_status = build_scaling_status_response(
            &key,
            &target_group_id,
            Some(&target_stats),
            &controller_state,
            &policy,
        );
        append_scaling_log_event(
            &paths,
            json!({
                "eventType": "scaling.evaluated",
                "timestamp": evaluate_at.clone(),
                "workdir": key.clone(),
                "requestId": request_id.clone(),
                "chiefGroupId": target_group_id.clone(),
                "reason": reconcile_reason.clone(),
                "policy": policy,
                "status": evaluated_status,
                "decisions": evaluate_payload_decisions,
            }),
            self.config.metrics_max_entries,
        )
        .await?;
        self.push_scaling_message(
            RuntimeScalingSocketPayload {
                workdir: key.clone(),
                chief_group_id: target_group_id.clone(),
                state: CAPACITY_CONTROLLER_EVALUATE.to_string(),
                event_type: "scaling.evaluated".to_string(),
                reason: reconcile_reason.clone(),
                timestamp: evaluate_at,
                decisions: evaluate_payload_decisions.clone(),
                status: evaluated_status.clone(),
            },
            Some(&key),
        );

        controller_state.phase = CAPACITY_CONTROLLER_APPLY.to_string();
        if planned.iter().any(|decision| {
            decision.action == ACTION_DOWN && decision.role_type == ROLE_TYPE_MEMBER
        }) {
            controller_state.phase = CAPACITY_CONTROLLER_DRAIN.to_string();
            let drain_at = Utc::now().to_rfc3339();
            let mut drained_member_ids = Vec::<String>::new();
            if let Some(down_decision) = planned.iter().find(|decision| {
                decision.role_type == ROLE_TYPE_MEMBER && decision.action == ACTION_DOWN
            }) {
                let mut candidates = target_stats.member_agent_ids.clone();
                candidates.retain(|member_id| {
                    !controller_state
                        .draining_members
                        .iter()
                        .any(|draining| draining.agent_id == *member_id)
                });
                candidates.sort();
                let selected: Vec<String> =
                    candidates.into_iter().take(down_decision.delta).collect();
                for member_id in &selected {
                    controller_state.draining_members.push(DrainingMemberState {
                        agent_id: member_id.clone(),
                        chief_group_id: target_group_id.clone(),
                        requested_at: drain_at.clone(),
                    });
                }
                drained_member_ids = selected;
            }

            append_scaling_log_event(
                &paths,
                json!({
                    "eventType": "member.drained",
                    "timestamp": drain_at.clone(),
                    "workdir": key.clone(),
                    "requestId": request_id.clone(),
                    "chiefGroupId": target_group_id.clone(),
                    "drainingMembers": drained_member_ids,
                    "state": CAPACITY_CONTROLLER_DRAIN,
                }),
                self.config.metrics_max_entries,
            )
            .await?;
            let drain_stats_map =
                compute_capacity_group_stats(&agents, &tasks, &controller_state.draining_members);
            let drain_status = build_scaling_status_response(
                &key,
                &target_group_id,
                drain_stats_map.get(target_group_id.as_str()),
                &controller_state,
                &policy,
            );
            self.push_scaling_message(
                RuntimeScalingSocketPayload {
                    workdir: key.clone(),
                    chief_group_id: target_group_id.clone(),
                    state: CAPACITY_CONTROLLER_DRAIN.to_string(),
                    event_type: "member.drained".to_string(),
                    reason: reconcile_reason.clone(),
                    timestamp: drain_at,
                    decisions: planned
                        .iter()
                        .map(|item| RuntimeScalingDecisionItem {
                            role_type: item.role_type.clone(),
                            action: item.action.clone(),
                            delta: item.delta as i32,
                            reason: item.reason.clone(),
                        })
                        .collect(),
                    status: drain_status,
                },
                Some(&key),
            );
            controller_state.phase = CAPACITY_CONTROLLER_APPLY.to_string();
        }

        let mut bucket = agents.clone();
        let mut applied = Vec::<RuntimeScalingDecisionItem>::new();
        for decision in planned.drain(..) {
            match (decision.role_type.as_str(), decision.action.as_str()) {
                (ROLE_TYPE_MEMBER, ACTION_UP) => {
                    let mut created = 0usize;
                    for index in 0..decision.delta {
                        let Some(reports_to) =
                            choose_parent_for_new_member(&target_group_id, &bucket)
                        else {
                            continue;
                        };
                        let agent = RuntimeUserAgent {
                            id: uuid::Uuid::new_v4().to_string(),
                            r#type: resolve_default_agent_provider("worker"),
                            display_name: format!("Worker {} {}", target_group_id, index + 1),
                            persona_summary: "자동 스케일업으로 생성된 실행 담당".to_string(),
                            org_level: "worker".to_string(),
                            role_name: "implementation-engineer".to_string(),
                            primary_goal: "백로그 처리량 안정화".to_string(),
                            reports_to: Some(reports_to),
                            created_at: Utc::now().to_rfc3339(),
                            tone: None,
                            strengths: vec![],
                            limitations: vec![],
                            primary_kpis: vec![],
                            model_override: None,
                            domain: None,
                        };
                        bucket.push(agent);
                        created += 1;
                    }
                    if created > 0 {
                        applied.push(RuntimeScalingDecisionItem {
                            role_type: ROLE_TYPE_MEMBER.to_string(),
                            action: ACTION_UP.to_string(),
                            delta: created as i32,
                            reason: decision.reason,
                        });
                    }
                }
                (ROLE_TYPE_MEMBER, ACTION_DOWN) => {
                    let mut removed = 0usize;
                    let draining_ids: Vec<String> = controller_state
                        .draining_members
                        .iter()
                        .filter(|item| item.chief_group_id == target_group_id)
                        .map(|item| item.agent_id.clone())
                        .collect();
                    for member_id in draining_ids.into_iter().take(decision.delta) {
                        if let Some(index) = bucket.iter().position(|agent| agent.id == member_id) {
                            bucket.remove(index);
                            removed += 1;
                        }
                    }
                    if removed > 0 {
                        controller_state.draining_members.retain(|item| {
                            if item.chief_group_id != target_group_id {
                                return true;
                            }
                            bucket.iter().any(|agent| agent.id == item.agent_id)
                        });
                        applied.push(RuntimeScalingDecisionItem {
                            role_type: ROLE_TYPE_MEMBER.to_string(),
                            action: ACTION_DOWN.to_string(),
                            delta: removed as i32,
                            reason: decision.reason,
                        });
                    }
                }
                // Lead activate/deactivate are no-ops in the 2-tier model
                (ROLE_TYPE_LEAD, ACTION_ACTIVATE) => {}
                (ROLE_TYPE_LEAD, ACTION_DEACTIVATE) => {}
                _ => {}
            }
        }

        validate_agent_topology(&bucket)?;
        let mut next_settings = settings.clone();
        next_settings.workdirs.insert(key.clone(), bucket.clone());
        self.repository.write_user_agents(&next_settings).await?;
        agents = bucket;

        controller_state.phase = CAPACITY_CONTROLLER_APPLY.to_string();
        controller_state.last_applied_at = Some(Utc::now().to_rfc3339());
        write_capacity_controller_state_for_paths(&paths, &controller_state).await?;

        let stats_map_after =
            compute_capacity_group_stats(&agents, &tasks, &controller_state.draining_members);
        let final_status = build_scaling_status_response(
            &key,
            &target_group_id,
            stats_map_after.get(target_group_id.as_str()),
            &controller_state,
            &policy,
        );
        let event_type = resolve_scaling_apply_event_type(&applied);
        let apply_at = Utc::now().to_rfc3339();
        append_scaling_log_event(
            &paths,
            json!({
                "eventType": event_type,
                "timestamp": apply_at.clone(),
                "workdir": key.clone(),
                "requestId": request_id.clone(),
                "chiefGroupId": target_group_id.clone(),
                "state": CAPACITY_CONTROLLER_APPLY,
                "reason": reconcile_reason.clone(),
                "appliedDecisions": applied,
                "status": final_status,
            }),
            self.config.metrics_max_entries,
        )
        .await?;
        self.push_scaling_message(
            RuntimeScalingSocketPayload {
                workdir: key.clone(),
                chief_group_id: target_group_id.clone(),
                state: CAPACITY_CONTROLLER_APPLY.to_string(),
                event_type: event_type.to_string(),
                reason: reconcile_reason,
                timestamp: apply_at,
                decisions: applied.clone(),
                status: final_status.clone(),
            },
            Some(&key),
        );

        // 에이전트 목록이 변경됐으므로 org_chart를 즉시 브로드캐스트한다.
        // 프론트엔드가 runtime:org_chart를 수신하면 에이전트 목록을 갱신한다.
        self.broadcast_org_chart_message(&key).await;

        Ok(RuntimeScalingReconcileResponse {
            ok: true,
            request_id,
            state: CAPACITY_CONTROLLER_APPLY.to_string(),
            applied_decisions: applied,
            status: final_status,
        })
    }

    pub async fn current_workdir(&self) -> Option<String> {
        let mut state = self.state.lock().await;
        state
            .active_runtimes
            .retain(|_, runtime| !runtime.join_handle.is_finished());
        if let Some(last) = state.last_active_workdir.clone()
            && let Some(active) = state.active_runtimes.get(&last)
            && !active.join_handle.is_finished()
        {
            return Some(last);
        }

        let next = state
            .active_runtimes
            .iter()
            .find(|(_, active)| !active.join_handle.is_finished())
            .map(|(workdir, _)| workdir.clone());
        state.last_active_workdir = next.clone();
        next
    }

    pub async fn init(
        &self,
        workdir: String,
        reset: ResetMode,
    ) -> Result<RuntimeSnapshot, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let normalized_key = runtime_workdir_key(&normalized);
        if reset != ResetMode::None {
            let _ = self.stop(Some(normalized_key.clone())).await?;
        }

        self.repository
            .init_workspace(normalized.clone(), reset)
            .await?;
        self.ensure_fixed_orchestrator_agent(&normalized_key)
            .await?;
        self.trigger_project_context_analysis(normalized.clone());
        self.trigger_rag_reindex_on_init(normalized.clone());
        self.start(normalized_key).await
    }

    async fn ensure_fixed_orchestrator_agent(
        &self,
        workdir_key: &str,
    ) -> Result<(), ApplicationError> {
        let mut settings = self.repository.read_user_agents().await?;
        let bucket = settings
            .workdirs
            .entry(workdir_key.to_string())
            .or_default();
        let mut changed = false;

        // Data migration: rename legacy org_levels
        for agent in bucket.iter_mut() {
            match agent.org_level.as_str() {
                "chief" => {
                    agent.org_level = "orchestrator".to_string();
                    changed = true;
                }
                "lead" | "member" => {
                    agent.org_level = "worker".to_string();
                    changed = true;
                }
                _ => {}
            }
        }

        if !bucket.iter().any(|agent| agent.org_level == "orchestrator") {
            bucket.insert(
                0,
                RuntimeUserAgent {
                    id: uuid::Uuid::new_v4().to_string(),
                    r#type: resolve_default_agent_provider("orchestrator"),
                    display_name: "Strategy Orchestrator".to_string(),
                    persona_summary:
                        "고정 운영 orchestrator. CEO 지시를 worker에게 위임하고 리스크를 통제한다."
                            .to_string(),
                    org_level: "orchestrator".to_string(),
                    role_name: "strategy-orchestrator".to_string(),
                    primary_goal: "CEO directive를 안정적으로 분해/위임하고 최종 책임을 진다."
                        .to_string(),
                    reports_to: None,
                    created_at: Utc::now().to_rfc3339(),
                    tone: None,
                    strengths: vec![],
                    limitations: vec![],
                    primary_kpis: vec![],
                    model_override: None,
                    domain: None,
                },
            );
            changed = true;
        }

        let Some(orchestrator_id) = bucket
            .iter()
            .find(|agent| agent.org_level == "orchestrator")
            .map(|agent| agent.id.clone())
        else {
            return Ok(());
        };

        // Ensure all workers report to orchestrator
        for worker in bucket
            .iter_mut()
            .filter(|agent| agent.org_level == "worker")
        {
            if worker.reports_to.as_deref() != Some(orchestrator_id.as_str()) {
                worker.reports_to = Some(orchestrator_id.clone());
                changed = true;
            }
        }

        if !changed {
            return Ok(());
        }

        validate_agent_topology(bucket)?;
        self.repository.write_user_agents(&settings).await?;
        self.broadcast_org_chart_message(workdir_key).await;
        Ok(())
    }

    /// Migrate agents for an existing workdir: chief→orchestrator, lead/member→worker,
    /// ensure orchestrator exists, fix reports_to hierarchy.
    /// Returns details of what was migrated.
    pub async fn migrate_agents(
        &self,
        workdir: String,
    ) -> Result<RuntimeMigrateAgentsResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let normalized_key = runtime_workdir_key(&normalized);
        let mut settings = self.repository.read_user_agents().await?;
        let bucket = settings.workdirs.entry(normalized_key.clone()).or_default();

        let mut details: Vec<RuntimeMigrateDetail> = Vec::new();

        // Rename legacy org_levels
        for agent in bucket.iter_mut() {
            let old = agent.org_level.clone();
            match old.as_str() {
                "chief" => {
                    agent.org_level = "orchestrator".to_string();
                    details.push(RuntimeMigrateDetail {
                        agent_id: agent.id.clone(),
                        display_name: agent.display_name.clone(),
                        old_org_level: old,
                        new_org_level: "orchestrator".to_string(),
                    });
                }
                "lead" | "member" => {
                    agent.org_level = "worker".to_string();
                    details.push(RuntimeMigrateDetail {
                        agent_id: agent.id.clone(),
                        display_name: agent.display_name.clone(),
                        old_org_level: old,
                        new_org_level: "worker".to_string(),
                    });
                }
                _ => {}
            }
        }

        // Ensure at least one orchestrator exists
        if !bucket.iter().any(|a| a.org_level == "orchestrator") {
            let new_agent = RuntimeUserAgent {
                id: uuid::Uuid::new_v4().to_string(),
                r#type: resolve_default_agent_provider("orchestrator"),
                display_name: "Strategy Orchestrator".to_string(),
                persona_summary:
                    "고정 운영 orchestrator. CEO 지시를 worker에게 위임하고 리스크를 통제한다."
                        .to_string(),
                org_level: "orchestrator".to_string(),
                role_name: "strategy-orchestrator".to_string(),
                primary_goal: "CEO directive를 안정적으로 분해/위임하고 최종 책임을 진다."
                    .to_string(),
                reports_to: None,
                created_at: chrono::Utc::now().to_rfc3339(),
                tone: None,
                strengths: vec![],
                limitations: vec![],
                primary_kpis: vec![],
                model_override: None,
                domain: None,
            };
            details.push(RuntimeMigrateDetail {
                agent_id: new_agent.id.clone(),
                display_name: new_agent.display_name.clone(),
                old_org_level: "(new)".to_string(),
                new_org_level: "orchestrator".to_string(),
            });
            bucket.insert(0, new_agent);
        }

        // Fix reports_to hierarchy
        let orchestrator_id = bucket
            .iter()
            .find(|a| a.org_level == "orchestrator")
            .map(|a| a.id.clone());
        if let Some(ref orch_id) = orchestrator_id {
            for worker in bucket.iter_mut().filter(|a| a.org_level == "worker") {
                if worker.reports_to.as_deref() != Some(orch_id.as_str()) {
                    worker.reports_to = Some(orch_id.clone());
                }
            }
        }

        let total_agents = bucket.len();
        let migrated_count = details.len();

        if migrated_count > 0 {
            validate_agent_topology(bucket)?;
            self.repository.write_user_agents(&settings).await?;
            self.broadcast_org_chart_message(&normalized_key).await;
        }

        Ok(RuntimeMigrateAgentsResponse {
            ok: true,
            migrated_count,
            total_agents,
            details,
        })
    }

    /// List available team templates.
    pub fn list_team_templates(&self) -> team_templates::TeamTemplateListResponse {
        team_templates::list_templates()
    }

    /// Recommend team templates based on project context.
    pub async fn recommend_team_templates(
        &self,
        workdir: String,
    ) -> Result<team_templates::TeamRecommendationResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let ctx_path = normalized
            .join(".agentCompany")
            .join("project-context.json");
        let ctx = if ctx_path.exists() {
            let content = fs::read_to_string(&ctx_path).await.unwrap_or_default();
            serde_json::from_str::<project_analyzer::ProjectContext>(&content).unwrap_or_default()
        } else {
            // Analyze on the fly if not yet cached
            project_analyzer::analyze_project(&normalized).await
        };
        Ok(team_templates::recommend_templates(&ctx))
    }

    /// Generate a team from natural language using LLM.
    pub async fn generate_team(
        &self,
        instruction: String,
    ) -> Result<team_templates::GenerateTeamResponse, ApplicationError> {
        let template = team_templates::generate_team_with_llm(&instruction)
            .await
            .map_err(|e| ApplicationError::Runtime(format!("팀 생성 실패: {e}")))?;

        Ok(team_templates::GenerateTeamResponse {
            ok: true,
            instruction: instruction.clone(),
            generated_template: template,
            message: "LLM이 팀 구성을 생성했습니다. 확인 후 배포해 주세요.".to_string(),
        })
    }

    /// Deploy a team template: replaces all agents in the workdir with the template team.
    pub async fn deploy_team_template(
        &self,
        workdir: String,
        template_id: String,
        replace_existing: bool,
    ) -> Result<team_templates::TeamTemplateDeployResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let normalized_key = runtime_workdir_key(&normalized);

        let template = team_templates::find_template(&template_id).ok_or_else(|| {
            ApplicationError::NotFound(format!("팀 템플릿 '{template_id}'을 찾을 수 없습니다."))
        })?;

        let new_agents = team_templates::instantiate_template_agents(&template);
        let mut settings = self.repository.read_user_agents().await?;
        let bucket = settings.workdirs.entry(normalized_key.clone()).or_default();

        if replace_existing {
            bucket.clear();
        }

        let created: Vec<team_templates::TeamTemplateCreatedAgent> = new_agents
            .iter()
            .map(|a| team_templates::TeamTemplateCreatedAgent {
                agent_id: a.id.clone(),
                display_name: a.display_name.clone(),
                org_level: a.org_level.clone(),
                role_name: a.role_name.clone(),
            })
            .collect();
        let total_created = created.len();

        bucket.extend(new_agents);
        validate_agent_topology(bucket)?;
        let all_agents = bucket.clone();
        self.repository.write_user_agents(&settings).await?;

        // Sync KB docs and broadcast
        let paths = self.repository.resolve_paths(normalized);
        for agent in &all_agents {
            let _ = sync_agent_knowledge_docs(&paths, agent).await;
        }
        self.broadcast_org_chart_message(&normalized_key).await;

        Ok(team_templates::TeamTemplateDeployResponse {
            ok: true,
            template_id: template.id,
            template_name: template.name,
            created_agents: created,
            total_created,
        })
    }

    /// Auto-compose a team based on project analysis.
    ///
    /// If `preview_only` is true, returns the analysis + proposed agents without deploying.
    /// If false, instantiates agents, validates topology, writes to agents.json, syncs KB docs.
    pub async fn auto_compose_team(
        &self,
        workdir: String,
        replace_existing: bool,
        preview_only: bool,
    ) -> Result<serde_json::Value, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;

        // Load or analyze project context
        let ctx_path = normalized
            .join(".agentCompany")
            .join("project-context.json");
        let ctx = if ctx_path.exists() {
            let content = fs::read_to_string(&ctx_path).await.unwrap_or_default();
            serde_json::from_str::<project_analyzer::ProjectContext>(&content).unwrap_or_default()
        } else {
            let c = project_analyzer::analyze_project(&normalized).await;
            let _ = project_analyzer::save_project_context(&normalized, &c).await;
            c
        };

        let preview = team_templates::compose_team_for_project(&ctx);

        if preview.agents.is_empty() || ctx.languages.is_empty() {
            return Err(ApplicationError::Runtime(
                "감지된 언어가 없어 팀을 구성할 수 없습니다. 프로젝트에 코드가 있는지 확인해 주세요."
                    .to_string(),
            ));
        }

        if preview_only {
            return serde_json::to_value(&preview)
                .map_err(|e| ApplicationError::Runtime(format!("직렬화 오류: {e}")));
        }

        // Deploy
        let normalized_key = runtime_workdir_key(&normalized);
        let new_agents = team_templates::instantiate_composed_agents(&preview.agents);
        let mut settings = self.repository.read_user_agents().await?;
        let bucket = settings.workdirs.entry(normalized_key.clone()).or_default();

        if replace_existing {
            bucket.clear();
        }

        let created: Vec<team_templates::TeamTemplateCreatedAgent> = new_agents
            .iter()
            .map(|a| team_templates::TeamTemplateCreatedAgent {
                agent_id: a.id.clone(),
                display_name: a.display_name.clone(),
                org_level: a.org_level.clone(),
                role_name: a.role_name.clone(),
            })
            .collect();
        let total_created = created.len();

        bucket.extend(new_agents);
        validate_agent_topology(bucket)?;
        let all_agents = bucket.clone();
        self.repository.write_user_agents(&settings).await?;

        // Sync KB docs and broadcast
        let paths = self.repository.resolve_paths(normalized);
        for agent in &all_agents {
            let _ = sync_agent_knowledge_docs(&paths, agent).await;
        }
        self.broadcast_org_chart_message(&normalized_key).await;

        let response = team_templates::AutoComposeDeployResponse {
            ok: true,
            analysis: preview.analysis,
            created_agents: created,
            total_created,
        };
        serde_json::to_value(&response)
            .map_err(|e| ApplicationError::Runtime(format!("직렬화 오류: {e}")))
    }

    /// Export current agents as a team template JSON.
    pub async fn export_agents(
        &self,
        workdir: String,
    ) -> Result<Vec<RuntimeUserAgent>, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let normalized_key = runtime_workdir_key(&normalized);
        let settings = self.repository.read_user_agents().await?;
        let agents = settings
            .workdirs
            .get(&normalized_key)
            .cloned()
            .unwrap_or_default();
        Ok(agents)
    }

    /// Import agents from a JSON array, replacing or appending.
    pub async fn import_agents(
        &self,
        workdir: String,
        agents_json: Vec<RuntimeUserAgent>,
        replace_existing: bool,
    ) -> Result<team_templates::TeamTemplateDeployResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let normalized_key = runtime_workdir_key(&normalized);

        let mut settings = self.repository.read_user_agents().await?;
        let bucket = settings.workdirs.entry(normalized_key.clone()).or_default();

        if replace_existing {
            bucket.clear();
        }

        // Reassign IDs and fix timestamps for imported agents
        let mut orchestrator_id: Option<String> = None;
        let mut created_list = Vec::new();
        for mut agent in agents_json {
            agent.id = uuid::Uuid::new_v4().to_string();
            agent.created_at = Utc::now().to_rfc3339();
            if agent.org_level == "orchestrator" {
                orchestrator_id = Some(agent.id.clone());
                agent.reports_to = None;
            }
            created_list.push(team_templates::TeamTemplateCreatedAgent {
                agent_id: agent.id.clone(),
                display_name: agent.display_name.clone(),
                org_level: agent.org_level.clone(),
                role_name: agent.role_name.clone(),
            });
            bucket.push(agent);
        }
        // Wire up workers to orchestrator if needed
        if let Some(ref orch_id) = orchestrator_id {
            for a in bucket.iter_mut() {
                if a.org_level == "worker" && a.reports_to.is_none() {
                    a.reports_to = Some(orch_id.clone());
                }
            }
        }

        let total_created = created_list.len();
        validate_agent_topology(bucket)?;
        let all_agents = bucket.clone();
        self.repository.write_user_agents(&settings).await?;

        let paths = self.repository.resolve_paths(normalized);
        for agent in &all_agents {
            let _ = sync_agent_knowledge_docs(&paths, agent).await;
        }
        self.broadcast_org_chart_message(&normalized_key).await;

        Ok(team_templates::TeamTemplateDeployResponse {
            ok: true,
            template_id: "imported".to_string(),
            template_name: "Imported Team".to_string(),
            created_agents: created_list,
            total_created,
        })
    }

    fn trigger_project_context_analysis(&self, workdir: PathBuf) {
        let repository = self.repository.clone();
        let push_tx = self.push_tx.clone();
        tokio::spawn(async move {
            let ctx = project_analyzer::analyze_project(&workdir).await;
            match project_analyzer::save_project_context(&workdir, &ctx).await {
                Ok(_) => {
                    info!(
                        "project context analyzed: root={}, languages=[{}], rust={}, node={}, python={}",
                        ctx.project_root,
                        ctx.languages.join(", "),
                        ctx.rust.as_ref().map(|r| r.members.len()).unwrap_or(0),
                        ctx.node.len(),
                        ctx.python.len(),
                    );
                }
                Err(e) => {
                    warn!("project context save failed: {e}");
                    return;
                }
            }

            // Auto-compose team if needed
            run_auto_compose_if_needed(&workdir, &ctx, &*repository, &push_tx).await;
        });
    }

    fn trigger_rag_reindex_on_init(&self, workdir: PathBuf) {
        if !self.config.rag_reindex_on_init {
            return;
        }

        self.trigger_rag_reindex_for_domain(workdir, None);
    }

    fn trigger_rag_reindex_for_domain(&self, workdir: PathBuf, domain: Option<&str>) {
        let workdir_display = workdir.to_string_lossy().to_string();
        let Some(rag_engine_root) = self
            .config
            .rag_engine_root
            .clone()
            .or_else(discover_rag_engine_root_runtime)
        else {
            warn!(
                "rag reindex skipped (engine root unresolved): workdir={}, domain={}, hint=set AGENT_COMPANY_RAG_ENGINE_ROOT or provision ~/.agentCompany/rag-engine/<version>",
                workdir_display,
                domain.unwrap_or("all")
            );
            return;
        };
        let Some(uv_binary) = resolve_uv_binary_runtime() else {
            warn!(
                "rag reindex skipped (uv unresolved): workdir={}, domain={}, hint=set AGENT_COMPANY_UV_BIN or install uv in PATH",
                workdir_display,
                domain.unwrap_or("all")
            );
            return;
        };
        let dispatch_args = RagReindexDispatchArgs {
            rag_engine_root,
            uv_binary_arg: uv_binary.to_string_lossy().to_string(),
            workdir,
            workdir_display,
            domain: domain.map(str::to_string),
            push_tx: self.push_tx.clone(),
        };
        tokio::spawn(async move {
            dispatch_rag_reindex(dispatch_args).await;
        });
    }

    pub async fn pause_task(
        &self,
        workdir: String,
        work_id: String,
    ) -> Result<RuntimeSnapshot, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let workdir_key = runtime_workdir_key(&normalized);
        let paths = self.repository.resolve_paths(normalized.clone());
        let mut tasks = self.repository.read_tasks(&paths).await?;

        let task = tasks
            .iter_mut()
            .find(|t| t.work_id == work_id)
            .ok_or_else(|| {
                ApplicationError::NotFound(format!("task를 찾을 수 없습니다: {}", work_id))
            })?;

        if is_done_task_status(&task.status) {
            return Err(ApplicationError::Validation(format!(
                "완료된 task는 정지할 수 없습니다: {}",
                work_id
            )));
        }
        if is_paused_task_status(&task.status) {
            return Err(ApplicationError::Validation(format!(
                "이미 정지된 task입니다: {}",
                work_id
            )));
        }

        let paused_from_status = task.status.clone();
        let resume_status = normalize_resume_target_status(paused_from_status.as_str())
            .unwrap_or("pending")
            .to_string();
        let pause_title = task.title.clone();
        let pause_risk_level = normalize_task_risk(task);
        task.status = "paused".to_string();
        self.repository.write_tasks(&paths, &tasks).await?;

        let pause_event = RuntimeEvent {
            timestamp: Utc::now().to_rfc3339(),
            level: "info".to_string(),
            stage: "PAUSED".to_string(),
            agent: "ceo-user".to_string(),
            workdir: workdir_key.clone(),
            work_id: work_id.clone(),
            operating_mode: read_operating_mode_from_config(&paths).await?,
            risk_level: pause_risk_level,
            policy_hash: read_policy_hash_for_paths(&paths).await?,
            title: Some(pause_title),
            message: format!(
                "task 일시정지 요청 수신: fromStatus={} resumeStatus={}",
                paused_from_status, resume_status
            ),
            source: Some("task-pause".to_string()),
        };
        self.repository.append_event(&paths, &pause_event).await?;

        let command_cancels = {
            let mut state = self.state.lock().await;
            let mut command_cancels = Vec::<(String, oneshot::Sender<String>)>::new();
            let mut remove_ids = Vec::<String>::new();
            for (request_id, command) in state.active_commands.iter_mut() {
                if runtime_workdir_key(&command.runtime_workdir) != workdir_key {
                    continue;
                }
                if command.work_id.as_deref() != Some(work_id.as_str()) {
                    continue;
                }
                if let Some(cancel_tx) = command.cancel_tx.take() {
                    command_cancels.push((request_id.clone(), cancel_tx));
                }
                remove_ids.push(request_id.clone());
            }
            for request_id in remove_ids {
                state.active_commands.remove(&request_id);
            }
            command_cancels
        };
        let cancelled_count = command_cancels.len();
        for (request_id, cancel_tx) in command_cancels {
            let _ = cancel_tx.send(format!(
                "TASK_PAUSE_REQUEST(workId={}, requestId={})",
                work_id, request_id
            ));
        }

        if cancelled_count > 0 {
            push_log_message(
                &self.push_tx,
                &workdir_key,
                "stdout",
                &format!(
                    "task 일시정지 요청으로 실행 중 명령 {}건을 취소했습니다. (workId={})",
                    cancelled_count, work_id
                ),
            );
        }
        if let Some(wakeup) = self.loop_wakeups.lock().await.get(&workdir_key) {
            wakeup.notify_one();
        }

        let (is_running, log_ref) = self.runtime_status_and_logs(&normalized).await;
        self.snapshot_for_workdir(normalized, &paths, log_ref, None, is_running)
            .await
    }

    pub async fn resume_task(
        &self,
        workdir: String,
        work_id: String,
    ) -> Result<RuntimeSnapshot, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let workdir_key = runtime_workdir_key(&normalized);
        let paths = self.repository.resolve_paths(normalized.clone());
        let mut tasks = self.repository.read_tasks(&paths).await?;

        let task = tasks
            .iter_mut()
            .find(|t| t.work_id == work_id)
            .ok_or_else(|| {
                ApplicationError::NotFound(format!("task를 찾을 수 없습니다: {}", work_id))
            })?;

        if !is_paused_task_status(&task.status) {
            return Err(ApplicationError::Validation(format!(
                "정지 상태가 아닌 task입니다: {} (현재 상태: {})",
                work_id, task.status
            )));
        }

        let resume_status = self
            .repository
            .read_events_tail(&paths, 2_000)
            .await?
            .into_iter()
            .rev()
            .find_map(|event| {
                if event.work_id != work_id || !event.stage.trim().eq_ignore_ascii_case("PAUSED") {
                    return None;
                }
                infer_resume_status_from_paused_event(&event)
            })
            .unwrap_or("pending")
            .to_string();
        let resume_title = task.title.clone();
        let resume_risk_level = normalize_task_risk(task);
        task.status = resume_status.clone();
        self.repository.write_tasks(&paths, &tasks).await?;

        let resume_event = RuntimeEvent {
            timestamp: Utc::now().to_rfc3339(),
            level: "info".to_string(),
            stage: "RESUME".to_string(),
            agent: "ceo-user".to_string(),
            workdir: workdir_key.clone(),
            work_id: work_id.clone(),
            operating_mode: read_operating_mode_from_config(&paths).await?,
            risk_level: resume_risk_level,
            policy_hash: read_policy_hash_for_paths(&paths).await?,
            title: Some(resume_title),
            message: format!(
                "task 재개 요청 수신: 이전 중단 지점에서 재개(status={})",
                resume_status
            ),
            source: Some("task-resume".to_string()),
        };
        self.repository.append_event(&paths, &resume_event).await?;

        if let Some(wakeup) = self.loop_wakeups.lock().await.get(&workdir_key) {
            wakeup.notify_one();
        }

        self.start(workdir_key).await
    }

    pub async fn retry_task(
        &self,
        workdir: String,
        work_id: String,
    ) -> Result<RuntimeSnapshot, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let workdir_key = normalized.to_string_lossy().to_string();
        let paths = self.repository.resolve_paths(normalized.clone());
        let mut tasks = self.repository.read_tasks(&paths).await?;

        let task = tasks
            .iter_mut()
            .find(|t| t.work_id == work_id)
            .ok_or_else(|| {
                ApplicationError::NotFound(format!("task를 찾을 수 없습니다: {}", work_id))
            })?;

        if task.status.trim().to_lowercase() != "blocked" {
            return Err(ApplicationError::Validation(format!(
                "blocked 상태 task만 재시도할 수 있습니다: {} (현재 상태: {})",
                work_id, task.status
            )));
        }

        let blocked_event = self
            .repository
            .read_events_tail(&paths, 2_000)
            .await?
            .into_iter()
            .rev()
            .find(|event| {
                event.work_id == work_id && event.stage.trim().eq_ignore_ascii_case("BLOCKED")
            });
        let retry_stage = blocked_event
            .as_ref()
            .and_then(infer_failed_stage_from_blocked_event);
        let retry_status = retry_stage
            .map(retry_status_from_stage)
            .unwrap_or("pending")
            .to_string();

        task.status = retry_status.clone();
        let retry_title = task.title.clone();
        let retry_risk_level = normalize_task_risk(task);

        self.repository.write_tasks(&paths, &tasks).await?;

        let runtime_event = RuntimeEvent {
            timestamp: Utc::now().to_rfc3339(),
            level: "info".to_string(),
            stage: "RETRY".to_string(),
            agent: "ceo-user".to_string(),
            workdir: workdir_key.clone(),
            work_id: work_id.clone(),
            operating_mode: read_operating_mode_from_config(&paths).await?,
            risk_level: retry_risk_level,
            policy_hash: read_policy_hash_for_paths(&paths).await?,
            title: Some(retry_title),
            message: match retry_stage {
                Some(stage) => format!(
                    "blocked 재시도 요청 수신: {} 단계부터 재개(status={})",
                    stage, retry_status
                ),
                None => format!(
                    "blocked 재시도 요청 수신: 실패 stage를 특정하지 못해 PLAN부터 재개(status={})",
                    retry_status
                ),
            },
            source: Some("task-retry".to_string()),
        };
        self.repository.append_event(&paths, &runtime_event).await?;

        if let Some(wakeup) = self.loop_wakeups.lock().await.get(&workdir_key) {
            wakeup.notify_one();
        }

        self.start(workdir_key).await
    }

    /// Phase 57: Pause the runtime loop for a workdir.
    /// The loop will sleep 500ms per iteration and skip all work while paused.
    pub async fn pause_runtime(&self, workdir: String) -> Result<(), ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let workdir_key = normalized.to_string_lossy().to_string();
        {
            let mut state = self.state.lock().await;
            state.paused_workdirs.insert(workdir_key.clone());
        }
        push_log_message(
            &self.push_tx,
            &workdir_key,
            "stdout",
            "[Phase 57] 런타임 루프 일시정지됨 (paused). /api/runtime/resume 로 재개하세요.",
        );
        Ok(())
    }

    /// Phase 57: Resume the runtime loop for a workdir.
    pub async fn resume_runtime(&self, workdir: String) -> Result<(), ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let workdir_key = normalized.to_string_lossy().to_string();
        {
            let mut state = self.state.lock().await;
            state.paused_workdirs.remove(&workdir_key);
        }
        // Wake the loop so it resumes immediately
        if let Some(wakeup) = self.loop_wakeups.lock().await.get(&workdir_key) {
            wakeup.notify_one();
        }
        push_log_message(
            &self.push_tx,
            &workdir_key,
            "stdout",
            "[Phase 57] 런타임 루프 재개됨 (resumed).",
        );
        Ok(())
    }

    pub async fn delete_task(
        &self,
        workdir: String,
        work_id: String,
    ) -> Result<RuntimeSnapshot, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let paths = self.repository.resolve_paths(normalized.clone());
        let mut tasks = self.repository.read_tasks(&paths).await?;

        let delete_index = tasks
            .iter()
            .position(|task| task.work_id == work_id)
            .ok_or_else(|| {
                ApplicationError::NotFound(format!("task를 찾을 수 없습니다: {}", work_id))
            })?;

        let current_status = tasks[delete_index].status.clone();
        if task_state_bucket(&current_status) == "in-progress" {
            return Err(ApplicationError::Validation(format!(
                "실행 중 task는 삭제할 수 없습니다. 먼저 일시정지 후 삭제해 주세요: {} (현재 상태: {})",
                work_id, current_status
            )));
        }

        tasks.remove(delete_index);
        self.repository.write_tasks(&paths, &tasks).await?;

        // 미완성 summary 정리: done 상태가 아닌 채로 삭제되면 summary 파일이
        // 불완전하거나 부재 상태이므로 RAG에서 제거한다.
        if task_state_bucket(&current_status) != "done" {
            let summaries_dir = std::path::Path::new(&normalized)
                .join(".agentCompany")
                .join("knowledge-base")
                .join("history")
                .join("summaries");
            let suffix = format!("-{}-summary.md", work_id);
            if let Ok(mut entries) = fs::read_dir(&summaries_dir).await {
                while let Ok(Some(entry)) = entries.next_entry().await {
                    let name = entry.file_name().to_string_lossy().to_string();
                    if name.ends_with(&suffix) {
                        let _ = fs::remove_file(entry.path()).await;
                        tracing::info!(
                            work_id = %work_id,
                            file = %name,
                            "미완성 cycle summary 삭제"
                        );
                    }
                }
            }
        }

        let (is_running, log_ref) = self.runtime_status_and_logs(&normalized).await;
        self.snapshot_for_workdir(normalized, &paths, log_ref, None, is_running)
            .await
    }

    pub async fn status(&self, workdir: String) -> Result<RuntimeSnapshot, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let paths = self.repository.resolve_paths(normalized.clone());

        let (is_running, log_ref) = self.runtime_status_and_logs(&normalized).await;
        if !is_running && self.repository.workspace_exists(&normalized).await {
            return self.start(runtime_workdir_key(&normalized)).await;
        }

        self.snapshot_for_workdir(normalized, &paths, log_ref, None, is_running)
            .await
    }

    pub async fn directive_status(
        &self,
        workdir: String,
        directive_id: String,
    ) -> Result<RuntimeDirectiveStatusResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let paths = self.repository.resolve_paths(normalized.clone());
        let tasks = self.repository.read_tasks(&paths).await?;
        let events = self
            .repository
            .read_events_tail(&paths, 2_000)
            .await
            .unwrap_or_default();
        let aggregated = aggregate_directive_status(directive_id.as_str(), &tasks, &events)
            .ok_or_else(|| {
                ApplicationError::NotFound(format!(
                    "directive를 찾을 수 없습니다: {}",
                    directive_id
                ))
            })?;

        Ok(RuntimeDirectiveStatusResponse {
            ok: true,
            request_id: format!("directive-status-{}", uuid::Uuid::new_v4()),
            workdir: normalized.to_string_lossy().to_string(),
            directive_id,
            status: aggregated.status,
            terminal: aggregated.terminal,
            task_count: aggregated.task_count,
            completed_tasks: aggregated.completed_tasks,
            blocked_tasks: aggregated.blocked_tasks,
            active_tasks: aggregated.active_tasks,
            work_ids: aggregated.work_ids,
            last_stage: aggregated.last_stage,
            blocked_reason: aggregated.blocked_reason,
        })
    }

    /// WORK 단계 통합 로그 파일(latest.log) 내용을 반환한다.
    /// 파일이 없으면 빈 문자열을 반환한다.
    pub async fn get_latest_logs(&self, workdir: String) -> Result<String, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let paths = self.repository.resolve_paths(normalized);
        let content = tokio::fs::read_to_string(&paths.latest_log_path)
            .await
            .unwrap_or_default();
        Ok(content)
    }

    /// 완료된 사이클의 요약 보고서를 반환한다.
    /// {workdir}/.agentCompany/knowledge-base/history/summaries/ 에서 work_id 매칭 파일을 찾는다.
    pub async fn get_cycle_report(
        &self,
        workdir: String,
        work_id: String,
    ) -> Result<crate::application::dto::runtime::RuntimeCycleReportResponse, ApplicationError>
    {
        let normalized = normalize_workdir(&workdir)?;
        let summaries_dir = std::path::Path::new(&normalized)
            .join(".agentCompany")
            .join("knowledge-base")
            .join("history")
            .join("summaries");

        let suffix = format!("-{}-summary.md", work_id);
        let mut matches: Vec<String> = Vec::new();

        if let Ok(mut entries) = fs::read_dir(&summaries_dir).await {
            while let Ok(Some(entry)) = entries.next_entry().await {
                let name = entry.file_name().to_string_lossy().to_string();
                if name.ends_with(&suffix) {
                    matches.push(name);
                }
            }
        }

        matches.sort(); // timestamp prefix → newest last
        let progress = read_cycle_report_progress(&normalized, &work_id).await;

        if let Some(file_name) = matches.last().cloned() {
            let file_path = summaries_dir.join(&file_name);
            let content = fs::read_to_string(&file_path).await.unwrap_or_default();

            // 제목 추출: YAML 프론트매터의 title 필드 또는 첫 번째 H1
            let title = extract_summary_title(&content, &work_id);

            // saved_at: 파일명 앞 두 토큰 (YYYYMMDD-HHMMSSmmm)
            let saved_at = file_name
                .splitn(3, '-')
                .take(2)
                .collect::<Vec<_>>()
                .join("-");
            let follow_up = build_compound_follow_up_suggestion(
                std::path::Path::new(&normalized),
                &work_id,
                &title,
            )
            .await;
            let follow_up_result = match follow_up {
                Some(item) => {
                    let directives = read_directive_records_for_paths(
                        &self.repository.resolve_paths(normalized.clone()),
                    )
                    .await
                    .unwrap_or_default();
                    let candidate_title = build_task_title_from_instruction(&item.directive_draft);
                    if let Some(repeated_directive_id) = find_repeated_follow_up_directive_id(
                        &directives,
                        &item.directive_draft,
                        &candidate_title,
                    ) {
                        (
                            false,
                            Some(format!(
                                "유사 follow-up 반복 감지: {}. 자동 생성은 중단했습니다. 계속하려면 confirmRepeat: true를 추가해 제출하세요.",
                                repeated_directive_id
                            )),
                            Some(format!("{}\nconfirmRepeat: true", item.directive_draft)),
                        )
                    } else {
                        (true, Some(item.summary), Some(item.directive_draft))
                    }
                }
                None => (false, None, None),
            };

            // Phase 51: phase-plan-followup.md → follow-up directive banner
            // follow_up 이 없는 경우에만 phase-plan-followup.md를 대체로 사용한다.
            let (follow_up_suggested, follow_up_summary, follow_up_directive_draft) = {
                let (mut suggested, mut summary, mut draft) = follow_up_result;
                if !suggested {
                    let phase_plan_path = std::path::Path::new(&normalized)
                        .join(".agentCompany")
                        .join("work")
                        .join(&work_id)
                        .join("phase-plan-followup.md");
                    if let Ok(content) = fs::read_to_string(&phase_plan_path).await {
                        let trimmed = content.trim();
                        if !trimmed.is_empty() {
                            suggested = true;
                            summary = Some(
                                "[Phase-Plan] 고복잡도 지시 자동 분할 제안이 있습니다. 다음 단계 지시로 등록하세요.".to_string(),
                            );
                            draft = Some(trimmed.to_string());
                        }
                    }
                }
                (suggested, summary, draft)
            };

            // Phase 50: REVIEW 달성도(completion_pct) 계산
            let completion_pct = load_review_completion_pct(&normalized, &work_id).await;

            let (report_phase_message, report_phase_updated_at) = match progress {
                Some(item) => (Some(item.message), Some(item.updated_at)),
                None => (
                    Some("보고서 생성이 완료되었습니다.".to_string()),
                    Some(Utc::now().to_rfc3339()),
                ),
            };
            clear_cycle_report_progress(&normalized, &work_id).await;

            Ok(
                crate::application::dto::runtime::RuntimeCycleReportResponse {
                    work_id,
                    title,
                    content,
                    saved_at,
                    has_report: true,
                    file_name,
                    follow_up_suggested,
                    follow_up_summary,
                    follow_up_directive_draft,
                    report_phase: Some("ready".to_string()),
                    report_phase_message,
                    report_phase_updated_at,
                    completion_pct,
                },
            )
        } else {
            let title = "보고서 생성 중...".to_string();
            let (phase, message, updated_at) = match progress {
                Some(item) => (item.phase, item.message, Some(item.updated_at)),
                None => (
                    "pending".to_string(),
                    "보고서 생성 작업을 준비 중입니다.".to_string(),
                    None,
                ),
            };
            Ok(
                crate::application::dto::runtime::RuntimeCycleReportResponse {
                    work_id,
                    title,
                    content: String::new(),
                    saved_at: String::new(),
                    has_report: false,
                    file_name: String::new(),
                    follow_up_suggested: false,
                    follow_up_summary: None,
                    follow_up_directive_draft: None,
                    report_phase: Some(phase),
                    report_phase_message: Some(message),
                    report_phase_updated_at: updated_at,
                    completion_pct: None,
                },
            )
        }
    }

    /// 경험 저장소의 에피소드 통계를 반환한다.
    pub async fn get_experience_stats(
        &self,
        workdir: String,
    ) -> Result<crate::application::dto::runtime::RuntimeExperienceStatsResponse, ApplicationError>
    {
        use crate::application::dto::runtime::{
            RuntimeAgentExperienceSummary, RuntimeEpisodeSummary, RuntimeExperienceStatsResponse,
        };

        let normalized = normalize_workdir(&workdir)?;
        let workdir_path = std::path::Path::new(&normalized);
        let episodes = experience_store::load_recent_episodes(workdir_path, 50).await;

        let total_episodes = episodes.len();

        // 파일 정확도 통계
        let accuracy_values: Vec<f64> = episodes.iter().filter_map(|ep| ep.file_accuracy).collect();
        let avg_file_accuracy = if accuracy_values.is_empty() {
            None
        } else {
            Some(accuracy_values.iter().sum::<f64>() / accuracy_values.len() as f64)
        };

        // 최근 10개 정확도 트렌드 (오래된→최신 순)
        let recent_accuracy_trend: Vec<f64> = {
            let mut trend: Vec<f64> = episodes
                .iter()
                .rev()
                .filter_map(|ep| ep.file_accuracy)
                .take(10)
                .collect();
            trend.reverse();
            trend
        };

        // 상위 5개 인사이트 — Phase 22: 최신성 가중치 기반 랭킹 (≤7d×1.0, ≤30d×0.7, >30d×0.3)
        let top_insights = experience_store::ranked_insights_with_decay(&episodes, 5);

        // 최근 에피소드 요약 (최대 20개)
        let recent_episodes: Vec<RuntimeEpisodeSummary> = episodes
            .iter()
            .take(20)
            .map(|ep| RuntimeEpisodeSummary {
                work_id: ep.work_id.clone(),
                task_title: ep.task_title.clone(),
                outcome: ep.outcome.to_string(),
                file_accuracy: ep.file_accuracy,
                insights_count: ep.insights.len(),
                created_at: ep.created_at.clone(),
                execution_mode: ep.execution_mode.clone(),
            })
            .collect();

        // 에이전트별 경험 요약 (member 에이전트 대상, 경험 점수 높은 순)
        let top_agents: Vec<RuntimeAgentExperienceSummary> = {
            let key = normalized.to_string_lossy().to_string();
            let member_ids: Vec<String> = self
                .repository
                .read_user_agents()
                .await
                .ok()
                .and_then(|s| s.workdirs.get(&key).cloned())
                .unwrap_or_default()
                .into_iter()
                .filter(|a| matches!(a.org_level.as_str(), "worker" | "member" | "lead"))
                .map(|a| a.id)
                .collect();

            if member_ids.is_empty() {
                Vec::new()
            } else {
                let mut summaries: Vec<RuntimeAgentExperienceSummary> =
                    experience_store::summarize_agent_experience(workdir_path, &member_ids, 30)
                        .await
                        .into_values()
                        .map(|s| RuntimeAgentExperienceSummary {
                            agent_id: s.agent_id,
                            episode_count: s.episode_count,
                            avg_file_accuracy: s.avg_file_accuracy,
                            success_rate: s.success_rate,
                            experience_score: s.experience_score,
                        })
                        .collect();
                summaries.sort_by(|a, b| {
                    b.experience_score
                        .cmp(&a.experience_score)
                        .then(a.agent_id.cmp(&b.agent_id))
                });
                summaries
            }
        };

        // Phase 10: 연속 실패 횟수 + 가장 빈번한 failure_kind
        let consecutive_failures = experience_store::count_consecutive_failures(workdir_path).await;
        let most_frequent_failure_kind = experience_store::most_frequent_failure_kind(&episodes);

        // Phase 13: 전체 / 최근 7일 성공률 + 전체 실패 수
        let success_rate_all = experience_store::compute_overall_success_rate(&episodes);
        let success_rate_7d = experience_store::compute_rolling_success_rate(&episodes, 7);
        let total_failures = experience_store::compute_total_failures(&episodes);

        // Phase 16: 경험 건강 점수
        let health_score = experience_store::compute_health_score(
            total_episodes,
            avg_file_accuracy,
            success_rate_all,
            consecutive_failures,
        );

        // Phase 54: 최근 20개 에피소드의 REVIEW 달성률 평균
        let avg_review_completion_pct: Option<f64> = {
            let mut pct_values: Vec<f64> = Vec::new();
            for ep in episodes.iter().take(20) {
                if let Some(pct) = load_review_completion_pct(workdir_path, &ep.work_id).await {
                    pct_values.push(pct as f64);
                }
            }
            if pct_values.is_empty() {
                None
            } else {
                Some(pct_values.iter().sum::<f64>() / pct_values.len() as f64)
            }
        };

        // Phase R5: 보정 계수 계산
        let calibration = reasoning_engine::compute_calibration_factor(&episodes);
        let avg_calibration_factor = if calibration == 1.0 {
            // 데이터 부족 (< 3 episodes with pre/post) → None
            let has_data = episodes
                .iter()
                .any(|ep| ep.pre_confidence.is_some() && ep.post_confidence.is_some());
            if has_data { Some(calibration) } else { None }
        } else {
            Some(calibration)
        };

        Ok(RuntimeExperienceStatsResponse {
            total_episodes,
            avg_file_accuracy,
            recent_accuracy_trend,
            top_insights,
            recent_episodes,
            top_agents,
            consecutive_failures,
            most_frequent_failure_kind,
            success_rate_all,
            success_rate_7d,
            total_failures,
            health_score,
            avg_review_completion_pct,
            avg_calibration_factor,
        })
    }

    /// Learning Engine: 학습 데이터를 수동 추출한다.
    pub async fn trigger_learning_extract(
        &self,
        workdir: String,
    ) -> Result<crate::application::dto::runtime::RuntimeLearningExtractResponse, ApplicationError>
    {
        let normalized = normalize_workdir(&workdir)?;
        let workdir_path = std::path::Path::new(&normalized);

        let Some(learning_root) = discover_learning_engine_root() else {
            return Err(ApplicationError::Runtime(
                "learning-engine root not found. Set AGENT_COMPANY_LEARNING_ENGINE_ROOT or place learning-engine/ next to mcp-server/".to_string(),
            ));
        };

        let Some(uv_bin) = resolve_uv_binary_runtime() else {
            return Err(ApplicationError::Runtime("uv binary not found".to_string()));
        };

        let project_arg = learning_root.to_string_lossy().to_string();
        let cli_path = learning_root
            .join("learning_engine")
            .join("cli.py")
            .to_string_lossy()
            .to_string();
        let workdir_arg = workdir_path.to_string_lossy().to_string();

        let output = tokio::process::Command::new(&uv_bin)
            .args([
                "run",
                "--project",
                &project_arg,
                &cli_path,
                "extract",
                "--workdir",
                &workdir_arg,
            ])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .output()
            .await
            .map_err(|e| ApplicationError::Runtime(format!("learning-engine spawn error: {e}")))?;

        let stdout_str = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr_str = String::from_utf8_lossy(&output.stderr).to_string();

        if !output.status.success() {
            return Err(ApplicationError::Runtime(format!(
                "learning-engine extract failed: {}",
                stderr_str.trim()
            )));
        }

        // summary.json 읽기
        let summary_path = workdir_path
            .join(".agentCompany")
            .join("learning-data")
            .join("summary.json");
        let summary = if summary_path.is_file() {
            tokio::fs::read_to_string(&summary_path)
                .await
                .ok()
                .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        } else {
            None
        };

        Ok(
            crate::application::dto::runtime::RuntimeLearningExtractResponse {
                success: true,
                message: stdout_str.trim().to_string(),
                summary,
            },
        )
    }

    /// Learning Engine: 학습 데이터 통계를 반환한다.
    pub async fn get_learning_stats(
        &self,
        workdir: String,
    ) -> Result<crate::application::dto::runtime::RuntimeLearningStatsResponse, ApplicationError>
    {
        let normalized = normalize_workdir(&workdir)?;
        let workdir_path = std::path::Path::new(&normalized);

        let learning_data_dir = workdir_path.join(".agentCompany").join("learning-data");

        let summary_path = learning_data_dir.join("summary.json");
        let summary = if summary_path.is_file() {
            tokio::fs::read_to_string(&summary_path)
                .await
                .ok()
                .and_then(|raw| serde_json::from_str::<serde_json::Value>(&raw).ok())
        } else {
            None
        };

        let features_path = learning_data_dir.join("features.parquet");
        let features_size_bytes = if features_path.is_file() {
            tokio::fs::metadata(&features_path)
                .await
                .ok()
                .map(|m| m.len())
        } else {
            None
        };

        let rewards_path = learning_data_dir.join("rewards.parquet");
        let rewards_size_bytes = if rewards_path.is_file() {
            tokio::fs::metadata(&rewards_path)
                .await
                .ok()
                .map(|m| m.len())
        } else {
            None
        };

        let has_learning_engine = discover_learning_engine_root().is_some();

        Ok(
            crate::application::dto::runtime::RuntimeLearningStatsResponse {
                has_learning_engine,
                has_data: summary.is_some(),
                summary,
                features_size_bytes,
                rewards_size_bytes,
            },
        )
    }

    /// Learning Engine RL: PPO 학습을 트리거한다.
    pub async fn trigger_learning_train(
        &self,
        workdir: String,
        timesteps: u32,
    ) -> Result<crate::application::dto::runtime::RuntimeLearningTrainResponse, ApplicationError>
    {
        let normalized = normalize_workdir(&workdir)?;

        let Some(learning_root) = discover_learning_engine_root() else {
            return Err(ApplicationError::Runtime(
                "learning-engine root not found".to_string(),
            ));
        };

        let Some(uv_bin) = resolve_uv_binary_runtime() else {
            return Err(ApplicationError::Runtime("uv binary not found".to_string()));
        };

        let project_arg = learning_root.to_string_lossy().to_string();
        let workdir_arg = normalized.to_string_lossy().to_string();
        let timesteps_str = timesteps.to_string();

        let output = tokio::process::Command::new(&uv_bin)
            .args([
                "run",
                "--project",
                &project_arg,
                "-m",
                "learning_engine",
                "train",
                "--workdir",
                &workdir_arg,
                "--timesteps",
                &timesteps_str,
            ])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .output()
            .await
            .map_err(|e| ApplicationError::Runtime(format!("train spawn error: {e}")))?;

        let stdout_str = String::from_utf8_lossy(&output.stdout).to_string();
        let stderr_str = String::from_utf8_lossy(&output.stderr).to_string();

        if !output.status.success() {
            return Err(ApplicationError::Runtime(format!(
                "training failed: {}",
                stderr_str.trim()
            )));
        }

        let model_dir = normalized
            .join(".agentCompany")
            .join("learning-data")
            .join("models")
            .join("orchestrator");
        let model_path = if model_dir.join("ppo_orchestrator.zip").exists() {
            Some(
                model_dir
                    .join("ppo_orchestrator.zip")
                    .to_string_lossy()
                    .to_string(),
            )
        } else {
            None
        };

        Ok(
            crate::application::dto::runtime::RuntimeLearningTrainResponse {
                success: true,
                message: stdout_str.trim().to_string(),
                model_path,
            },
        )
    }

    /// Learning Engine RL: 학습된 모델로 오케스트레이션 추천을 생성한다.
    pub async fn get_learning_predict(
        &self,
        workdir: String,
        state: Option<serde_json::Value>,
    ) -> Result<crate::application::dto::runtime::RuntimeLearningPredictResponse, ApplicationError>
    {
        let normalized = normalize_workdir(&workdir)?;

        let state_json = if let Some(s) = state {
            serde_json::to_string(&s).unwrap_or_default()
        } else {
            // 최근 에피소드에서 state 자동 추출
            let episodes = experience_store::load_recent_episodes(&normalized, 1).await;
            if episodes.is_empty() {
                return Err(ApplicationError::Runtime(
                    "no episodes found for prediction".to_string(),
                ));
            }
            serde_json::to_string(&episodes[0]).unwrap_or_default()
        };

        let result = query_rl_orchestrator(&normalized, &state_json).await;

        match result {
            Some(recommendation) => {
                let source = recommendation
                    .get("source")
                    .and_then(|v| v.as_str())
                    .map(String::from);
                Ok(
                    crate::application::dto::runtime::RuntimeLearningPredictResponse {
                        recommendation,
                        source,
                    },
                )
            }
            None => {
                // 모델 없음 — 기본 추천
                let default_rec = serde_json::json!({
                    "agent_type": "claude",
                    "member_count": 1,
                    "timeout_sec": 600,
                    "retry_attempts": 3,
                    "source": "default (no model)"
                });
                Ok(
                    crate::application::dto::runtime::RuntimeLearningPredictResponse {
                        recommendation: default_rec,
                        source: Some("default (no model)".to_string()),
                    },
                )
            }
        }
    }

    /// DL 품질 예측: 사이클 성공/실패 확률 + 품질 점수 + 실패 유형 예측.
    pub async fn predict_quality(
        &self,
        workdir: String,
        state: Option<serde_json::Value>,
    ) -> Result<crate::application::dto::runtime::RuntimeQualityPredictResponse, ApplicationError>
    {
        let normalized = normalize_workdir(&workdir)?;

        let Some(learning_root) = discover_learning_engine_root() else {
            return Err(ApplicationError::Runtime(
                "learning-engine root not found".to_string(),
            ));
        };

        let Some(uv_bin) = resolve_uv_binary_runtime() else {
            return Err(ApplicationError::Runtime("uv binary not found".to_string()));
        };

        let model_dir = normalized
            .join(".agentCompany")
            .join("learning-data")
            .join("models")
            .join("quality");
        let model_dir_arg = model_dir.to_string_lossy().to_string();

        let state_json = if let Some(s) = state {
            serde_json::to_string(&s).unwrap_or_default()
        } else {
            let episodes = experience_store::load_recent_episodes(&normalized, 1).await;
            if episodes.is_empty() {
                return Err(ApplicationError::Runtime(
                    "no episodes found for prediction".to_string(),
                ));
            }
            serde_json::to_string(&episodes[0]).unwrap_or_default()
        };

        let project_arg = learning_root.to_string_lossy().to_string();

        let output = tokio::process::Command::new(&uv_bin)
            .args([
                "run",
                "--project",
                &project_arg,
                "-m",
                "learning_engine.dl.inference",
                "--model-dir",
                &model_dir_arg,
                "--state-json",
                &state_json,
            ])
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .output()
            .await
            .map_err(|e| ApplicationError::Runtime(format!("quality predict spawn error: {e}")))?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        let prediction: serde_json::Value = serde_json::from_str(stdout.trim())
            .unwrap_or_else(|_| serde_json::json!({"error": "parse failed", "raw": stdout.trim()}));

        Ok(crate::application::dto::runtime::RuntimeQualityPredictResponse { prediction })
    }

    // ── Layer 4: Prompt Evolution ────────────────────────────────────────────

    /// 프롬프트 진화 초기 집단을 생성한다.
    pub async fn evo_init(
        &self,
        workdir: String,
        pop_size: Option<u32>,
    ) -> Result<crate::application::dto::runtime::RuntimeEvoInitResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let norm_str = normalized.to_string_lossy().to_string();
        let pop_str = pop_size.unwrap_or(10).to_string();
        let result = self
            .call_evo_subprocess(
                &norm_str,
                &["init", "--workdir", &norm_str, "--pop-size", &pop_str],
            )
            .await?;

        Ok(crate::application::dto::runtime::RuntimeEvoInitResponse {
            status: result["status"].as_str().unwrap_or("unknown").to_string(),
            generation: result["generation"].as_u64().unwrap_or(0) as u32,
            population_size: result["population_size"].as_u64().unwrap_or(0) as u32,
        })
    }

    /// 실행할 프롬프트 genome을 선택한다.
    pub async fn evo_select(
        &self,
        workdir: String,
        work_id: String,
        epsilon: Option<f64>,
    ) -> Result<crate::application::dto::runtime::RuntimeEvoSelectResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let norm_str = normalized.to_string_lossy().to_string();
        let eps = epsilon.unwrap_or(0.2).to_string();
        let result = self
            .call_evo_subprocess(
                &norm_str,
                &[
                    "select",
                    "--workdir",
                    &norm_str,
                    "--work-id",
                    &work_id,
                    "--epsilon",
                    &eps,
                ],
            )
            .await?;

        Ok(crate::application::dto::runtime::RuntimeEvoSelectResponse {
            genome_id: result["genome_id"].as_str().unwrap_or("").to_string(),
            generation: result["generation"].as_u64().unwrap_or(0) as u32,
            genes: result["genes"].clone(),
            modifiers: result["modifiers"].clone(),
            fitness: result["fitness"].as_f64().unwrap_or(0.0),
            episode_count: result["episode_count"].as_u64().unwrap_or(0) as u32,
        })
    }

    /// 에피소드 결과 기반으로 프롬프트 집단을 진화시킨다.
    pub async fn evo_evolve(
        &self,
        workdir: String,
    ) -> Result<crate::application::dto::runtime::RuntimeEvoEvolveResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let norm_str = normalized.to_string_lossy().to_string();
        let result = self
            .call_evo_subprocess(&norm_str, &["evolve", "--workdir", &norm_str])
            .await?;

        Ok(crate::application::dto::runtime::RuntimeEvoEvolveResponse {
            status: result["status"].as_str().unwrap_or("unknown").to_string(),
            generation: result["generation"].as_u64().unwrap_or(0) as u32,
            prev_best_fitness: result.get("prev_best_fitness").and_then(|v| v.as_f64()),
            prev_best_genome_id: result
                .get("prev_best_genome_id")
                .and_then(|v| v.as_str())
                .map(String::from),
            new_best_genome_id: result
                .get("new_best_genome_id")
                .and_then(|v| v.as_str())
                .map(String::from),
            elite_preserved: result
                .get("elite_preserved")
                .and_then(|v| v.as_u64())
                .map(|v| v as u32),
            population_size: result
                .get("population_size")
                .and_then(|v| v.as_u64())
                .map(|v| v as u32),
            message: result
                .get("message")
                .and_then(|v| v.as_str())
                .map(String::from),
        })
    }

    /// 프롬프트 진화 현재 상태를 반환한다.
    pub async fn evo_status(
        &self,
        workdir: String,
    ) -> Result<crate::application::dto::runtime::RuntimeEvoStatusResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let norm_str = normalized.to_string_lossy().to_string();
        let result = self
            .call_evo_subprocess(&norm_str, &["status", "--workdir", &norm_str])
            .await?;

        Ok(crate::application::dto::runtime::RuntimeEvoStatusResponse {
            initialized: result["initialized"].as_bool().unwrap_or(false),
            generation: result["generation"].as_u64().unwrap_or(0) as u32,
            population_size: result["population_size"].as_u64().unwrap_or(0) as u32,
            total_assignments: result
                .get("total_assignments")
                .and_then(|v| v.as_u64())
                .map(|v| v as u32),
            best_genome_id: result
                .get("best_genome_id")
                .and_then(|v| v.as_str())
                .map(String::from),
            best_fitness: result.get("best_fitness").and_then(|v| v.as_f64()),
            avg_fitness: result.get("avg_fitness").and_then(|v| v.as_f64()),
            best_genes: result.get("best_genes").cloned(),
            genomes: result.get("genomes").cloned(),
        })
    }

    /// 프롬프트 진화 subprocess 호출 유틸리티.
    async fn call_evo_subprocess(
        &self,
        _workdir: &str,
        sub_args: &[&str],
    ) -> Result<serde_json::Value, ApplicationError> {
        let Some(learning_root) = discover_learning_engine_root() else {
            return Err(ApplicationError::Runtime(
                "learning-engine root not found".to_string(),
            ));
        };

        let Some(uv_bin) = resolve_uv_binary_runtime() else {
            return Err(ApplicationError::Runtime("uv binary not found".to_string()));
        };

        let project_arg = learning_root.to_string_lossy().to_string();

        let mut args = vec![
            "run",
            "--project",
            &project_arg,
            "-m",
            "learning_engine.evo.inference",
        ];
        args.extend_from_slice(sub_args);

        let output = tokio::process::Command::new(&uv_bin)
            .args(&args)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .output()
            .await
            .map_err(|e| ApplicationError::Runtime(format!("evo subprocess spawn error: {e}")))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(ApplicationError::Runtime(format!(
                "evo subprocess failed: {}",
                stderr.chars().take(500).collect::<String>()
            )));
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        serde_json::from_str(stdout.trim())
            .map_err(|e| ApplicationError::Runtime(format!("evo output parse error: {e}")))
    }

    /// 사이클 시작 시 genome을 선택하고 modifiers를 반환한다 (내부 사용).
    pub(super) async fn select_prompt_genome(
        &self,
        workdir: &str,
        work_id: &str,
    ) -> Option<serde_json::Value> {
        match self
            .call_evo_subprocess(
                workdir,
                &[
                    "select",
                    "--workdir",
                    workdir,
                    "--work-id",
                    work_id,
                    "--epsilon",
                    "0.2",
                ],
            )
            .await
        {
            Ok(result) => {
                let modifiers = result.get("modifiers").cloned().unwrap_or_default();
                if modifiers.is_object() && !modifiers.as_object().map_or(true, |m| m.is_empty()) {
                    Some(modifiers)
                } else {
                    None
                }
            }
            Err(_) => None,
        }
    }

    // ── Layer 5: Meta-Learning (Self-Improvement Loop) ─────────────────────

    /// 병목 감지 + Self-Directive 자동 생성.
    pub async fn meta_analyze(
        &self,
        workdir: String,
    ) -> Result<crate::application::dto::runtime::RuntimeMetaAnalyzeResponse, ApplicationError>
    {
        let normalized = normalize_workdir(&workdir)?;
        let norm_str = normalized.to_string_lossy().to_string();
        let result = self
            .call_meta_subprocess(&norm_str, &["analyze", "--workdir", &norm_str])
            .await?;

        Ok(
            crate::application::dto::runtime::RuntimeMetaAnalyzeResponse {
                bottleneck_count: result["bottleneck_count"].as_u64().unwrap_or(0) as u32,
                bottlenecks: result.get("bottlenecks").cloned().unwrap_or_default(),
                directive_count: result["directive_count"].as_u64().unwrap_or(0) as u32,
                directives: result.get("directives").cloned().unwrap_or_default(),
            },
        )
    }

    /// Self-Directive 및 A/B 테스트 현황 조회.
    pub async fn meta_status(
        &self,
        workdir: String,
    ) -> Result<crate::application::dto::runtime::RuntimeMetaStatusResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let norm_str = normalized.to_string_lossy().to_string();
        let result = self
            .call_meta_subprocess(&norm_str, &["status", "--workdir", &norm_str])
            .await?;

        Ok(
            crate::application::dto::runtime::RuntimeMetaStatusResponse {
                total_directives: result["total_directives"].as_u64().unwrap_or(0) as u32,
                pending: result["pending"].as_u64().unwrap_or(0) as u32,
                approved: result["approved"].as_u64().unwrap_or(0) as u32,
                executed: result["executed"].as_u64().unwrap_or(0) as u32,
                rejected: result["rejected"].as_u64().unwrap_or(0) as u32,
                directives: result.get("directives").cloned().unwrap_or_default(),
                ab_tests: result.get("ab_tests").cloned().unwrap_or_default(),
            },
        )
    }

    /// Self-Directive 승인 (CEO Human-in-the-loop).
    pub async fn meta_approve(
        &self,
        workdir: String,
        directive_id: String,
    ) -> Result<crate::application::dto::runtime::RuntimeMetaApproveResponse, ApplicationError>
    {
        let normalized = normalize_workdir(&workdir)?;
        let norm_str = normalized.to_string_lossy().to_string();
        let result = self
            .call_meta_subprocess(
                &norm_str,
                &[
                    "approve",
                    "--workdir",
                    &norm_str,
                    "--directive-id",
                    &directive_id,
                ],
            )
            .await?;

        Ok(
            crate::application::dto::runtime::RuntimeMetaApproveResponse {
                status: result["status"].as_str().unwrap_or("unknown").to_string(),
                directive_id: result["directive_id"].as_str().unwrap_or("").to_string(),
                directive_text: result
                    .get("directive_text")
                    .and_then(|v| v.as_str())
                    .map(String::from),
                title: result
                    .get("title")
                    .and_then(|v| v.as_str())
                    .map(String::from),
                target_files: result
                    .get("target_files")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|v| v.as_str().map(String::from))
                            .collect()
                    }),
                dod: result.get("dod").and_then(|v| v.as_array()).map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(String::from))
                        .collect()
                }),
                verification_commands: result
                    .get("verification_commands")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|v| v.as_str().map(String::from))
                            .collect()
                    }),
            },
        )
    }

    /// Self-Directive 거부.
    pub async fn meta_reject(
        &self,
        workdir: String,
        directive_id: String,
    ) -> Result<crate::application::dto::runtime::RuntimeMetaApproveResponse, ApplicationError>
    {
        let normalized = normalize_workdir(&workdir)?;
        let norm_str = normalized.to_string_lossy().to_string();
        let result = self
            .call_meta_subprocess(
                &norm_str,
                &[
                    "reject",
                    "--workdir",
                    &norm_str,
                    "--directive-id",
                    &directive_id,
                ],
            )
            .await?;

        Ok(
            crate::application::dto::runtime::RuntimeMetaApproveResponse {
                status: result["status"].as_str().unwrap_or("unknown").to_string(),
                directive_id: result["directive_id"].as_str().unwrap_or("").to_string(),
                directive_text: None,
                title: None,
                target_files: None,
                dod: None,
                verification_commands: None,
            },
        )
    }

    /// A/B 테스트 생성 (baseline 기록).
    pub async fn meta_ab_create(
        &self,
        workdir: String,
        directive_id: String,
    ) -> Result<crate::application::dto::runtime::RuntimeMetaABResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let norm_str = normalized.to_string_lossy().to_string();
        let result = self
            .call_meta_subprocess(
                &norm_str,
                &[
                    "ab-create",
                    "--workdir",
                    &norm_str,
                    "--directive-id",
                    &directive_id,
                ],
            )
            .await?;

        Ok(crate::application::dto::runtime::RuntimeMetaABResponse { result })
    }

    /// A/B 테스트 평가 (treatment vs baseline).
    pub async fn meta_ab_eval(
        &self,
        workdir: String,
        test_id: String,
    ) -> Result<crate::application::dto::runtime::RuntimeMetaABResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let norm_str = normalized.to_string_lossy().to_string();
        let result = self
            .call_meta_subprocess(
                &norm_str,
                &["ab-eval", "--workdir", &norm_str, "--test-id", &test_id],
            )
            .await?;

        Ok(crate::application::dto::runtime::RuntimeMetaABResponse { result })
    }

    /// Meta-Learning subprocess 호출 유틸리티.
    async fn call_meta_subprocess(
        &self,
        _workdir: &str,
        sub_args: &[&str],
    ) -> Result<serde_json::Value, ApplicationError> {
        let Some(learning_root) = discover_learning_engine_root() else {
            return Err(ApplicationError::Runtime(
                "learning-engine root not found".to_string(),
            ));
        };

        let Some(uv_bin) = resolve_uv_binary_runtime() else {
            return Err(ApplicationError::Runtime("uv binary not found".to_string()));
        };

        let project_arg = learning_root.to_string_lossy().to_string();

        let mut args = vec![
            "run",
            "--project",
            &project_arg,
            "-m",
            "learning_engine.meta.inference",
        ];
        args.extend_from_slice(sub_args);

        let output = tokio::process::Command::new(&uv_bin)
            .args(&args)
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .output()
            .await
            .map_err(|e| ApplicationError::Runtime(format!("meta subprocess spawn error: {e}")))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(ApplicationError::Runtime(format!(
                "meta subprocess failed: {}",
                stderr.chars().take(500).collect::<String>()
            )));
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        serde_json::from_str(stdout.trim())
            .map_err(|e| ApplicationError::Runtime(format!("meta output parse error: {e}")))
    }

    /// Phase 24: 최근 `days`일 동안의 날짜별 에피소드 타임라인을 반환한다.
    pub async fn get_experience_timeline(
        &self,
        workdir: String,
        days: usize,
    ) -> Result<crate::application::dto::runtime::RuntimeExperienceTimelineResponse, ApplicationError>
    {
        use crate::application::dto::runtime::{
            RuntimeEpisodeDayItem, RuntimeExperienceTimelineResponse,
        };

        let normalized = normalize_workdir(&workdir)?;
        let workdir_path = std::path::Path::new(&normalized);
        let safe_days = days.clamp(7, 90);

        let day_data = experience_store::build_episode_timeline(workdir_path, safe_days).await;

        let items: Vec<RuntimeEpisodeDayItem> = day_data
            .into_iter()
            .map(|d| RuntimeEpisodeDayItem {
                total_count: d.success_count + d.failure_count,
                date: d.date,
                success_count: d.success_count,
                failure_count: d.failure_count,
            })
            .collect();

        Ok(RuntimeExperienceTimelineResponse {
            workdir: normalized.to_string_lossy().to_string(),
            days: safe_days,
            items,
        })
    }

    /// Phase 25: 최근 실패 에피소드를 바탕으로 다음 지시 제안을 반환한다.
    pub async fn get_next_directive_suggestion(
        &self,
        workdir: String,
    ) -> Result<
        crate::application::dto::runtime::RuntimeNextDirectiveSuggestionResponse,
        ApplicationError,
    > {
        use crate::application::dto::runtime::RuntimeNextDirectiveSuggestionResponse;

        let normalized = normalize_workdir(&workdir)?;
        let workdir_path = std::path::Path::new(&normalized);

        let result = experience_store::generate_next_directive_suggestion(workdir_path).await;

        let generated_at = Utc::now().to_rfc3339();
        Ok(match result {
            Some((suggestion, reason, based_on_work_id)) => {
                RuntimeNextDirectiveSuggestionResponse {
                    workdir: normalized.to_string_lossy().to_string(),
                    has_suggestion: true,
                    suggested_next_directive: Some(suggestion),
                    reason: Some(reason),
                    based_on_work_id: Some(based_on_work_id),
                    generated_at: Some(generated_at),
                }
            }
            None => RuntimeNextDirectiveSuggestionResponse {
                workdir: normalized.to_string_lossy().to_string(),
                has_suggestion: false,
                suggested_next_directive: None,
                reason: None,
                based_on_work_id: None,
                generated_at: None,
            },
        })
    }

    /// Phase 33: 에이전트 × 단계별 성공률 히트맵 데이터 반환.
    pub async fn get_agent_heatmap(
        &self,
        workdir: String,
    ) -> Result<crate::application::dto::runtime::RuntimeAgentHeatmapResponse, ApplicationError>
    {
        use crate::application::dto::runtime::{
            RuntimeAgentHeatmapResponse, RuntimeAgentHeatmapRow,
        };

        let normalized = normalize_workdir(&workdir)?;
        let workdir_path = std::path::Path::new(&normalized);
        let workdir_str = normalized.to_string_lossy().to_string();

        // 최근 300개 metrics 이벤트에서 stage.execution.blocked 수집
        let (_, events) = reporting::read_recent_metrics_events(
            &self.repository.resolve_paths(normalized.clone()),
            300,
        )
        .await
        .unwrap_or_default();

        let stages = vec![
            "PLAN".to_string(),
            "WORK".to_string(),
            "REVIEW".to_string(),
            "COMPOUND".to_string(),
        ];

        // agent × stage별 blocked 횟수 집계 (blocked = failure)
        let mut blocked_counts: std::collections::HashMap<(String, String), usize> =
            std::collections::HashMap::new();
        for event in &events {
            if event.get("eventType").and_then(|v| v.as_str()) == Some("stage.execution.blocked") {
                let agent_id = event
                    .get("agent")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let stage = event
                    .get("stage")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_uppercase();
                if !agent_id.is_empty() && stages.contains(&stage) {
                    *blocked_counts.entry((agent_id, stage)).or_insert(0) += 1;
                }
            }
        }

        // 에피소드에서 에이전트별 성공/실패 통계 (stage 정보 없음 → WORK 대리 사용)
        let episodes = experience_store::load_recent_episodes(workdir_path, 100).await;

        // 에이전트 목록 수집 (metrics 이벤트 + 에피소드 assignee 합집합)
        let mut agent_ids: std::collections::HashSet<String> = std::collections::HashSet::new();
        for (key, _) in &blocked_counts {
            agent_ids.insert(key.0.clone());
        }
        for ep in &episodes {
            if !ep.assignee.is_empty() {
                agent_ids.insert(ep.assignee.clone());
            }
        }

        // 에이전트별 WORK 성공/실패 집계 (episode 기반)
        let mut work_success: std::collections::HashMap<String, (usize, usize)> =
            std::collections::HashMap::new(); // (success, total)
        for ep in &episodes {
            let entry = work_success.entry(ep.assignee.clone()).or_insert((0, 0));
            entry.1 += 1;
            if ep.outcome.is_success() {
                entry.0 += 1;
            }
        }

        let mut rows: Vec<RuntimeAgentHeatmapRow> = agent_ids
            .into_iter()
            .map(|agent_id| {
                let mut stage_success_rates = std::collections::HashMap::new();
                let mut stage_total_counts = std::collections::HashMap::new();

                for stage in &stages {
                    let blocked = blocked_counts
                        .get(&(agent_id.clone(), stage.clone()))
                        .copied()
                        .unwrap_or(0);

                    if stage == "WORK" {
                        // WORK: episode 기반 성공률 우선
                        if let Some((succ, total)) = work_success.get(&agent_id) {
                            if *total > 0 {
                                let rate = *succ as f64 / *total as f64;
                                // blocked 패널티 반영
                                let effective_total = (total + blocked).max(1);
                                let effective_rate = *succ as f64 / effective_total as f64;
                                stage_success_rates.insert(stage.clone(), effective_rate);
                                stage_total_counts.insert(stage.clone(), effective_total);
                                let _ = rate; // used above
                                continue;
                            }
                        }
                    }

                    if blocked > 0 {
                        // blocked만 있으면 0.0 성공률
                        stage_success_rates.insert(stage.clone(), 0.0);
                        stage_total_counts.insert(stage.clone(), blocked);
                    }
                }
                RuntimeAgentHeatmapRow {
                    agent_id,
                    stage_success_rates,
                    stage_total_counts,
                }
            })
            .collect();

        rows.sort_by(|a, b| a.agent_id.cmp(&b.agent_id));

        Ok(RuntimeAgentHeatmapResponse {
            workdir: workdir_str,
            rows,
            stages,
        })
    }

    // Phase 42: 사이클 완료율 API
    pub async fn get_cycle_completion(
        &self,
        workdir: String,
    ) -> Result<crate::application::dto::runtime::RuntimeCycleCompletionResponse, ApplicationError>
    {
        use crate::application::dto::runtime::{
            CycleCompletionDayItem, RuntimeCycleCompletionResponse,
        };

        let normalized = normalize_workdir(&workdir)?;
        let workdir_path = std::path::Path::new(&normalized);

        let episodes = experience_store::load_recent_episodes(workdir_path, 500).await;

        let total = episodes.len();
        let success_count = episodes.iter().filter(|ep| ep.outcome.is_success()).count();
        let failure_count = total - success_count;
        let success_rate = if total == 0 {
            0.0
        } else {
            success_count as f64 / total as f64
        };

        // 최근 14일 일별 집계
        let today = chrono::Utc::now().date_naive();
        let mut day_map: std::collections::HashMap<String, (usize, usize)> = (0..14)
            .map(|i| {
                let date = today - chrono::Duration::days(i);
                (date.format("%Y-%m-%d").to_string(), (0usize, 0usize))
            })
            .collect();

        for ep in &episodes {
            let date_str: String = ep.created_at.split('T').next().unwrap_or("").to_string();
            if let Some(entry) = day_map.get_mut(&date_str) {
                if ep.outcome.is_success() {
                    entry.0 += 1;
                } else {
                    entry.1 += 1;
                }
            }
        }

        let mut recent_trend: Vec<CycleCompletionDayItem> = day_map
            .into_iter()
            .map(|(date, (s, f))| CycleCompletionDayItem {
                date,
                success: s,
                failure: f,
            })
            .collect();
        recent_trend.sort_by(|a, b| a.date.cmp(&b.date));

        let workdir_str = normalized.to_string_lossy().to_string();
        Ok(RuntimeCycleCompletionResponse {
            workdir: workdir_str,
            total_cycles: total,
            success_count,
            failure_count,
            success_rate,
            recent_trend,
        })
    }

    /// Phase 49: CEO 지시 이력 — 모든 에피소드를 directive_id 기준으로 그룹화해 이력을 반환한다.
    pub async fn get_directive_history(
        &self,
        workdir: String,
    ) -> Result<crate::application::dto::runtime::RuntimeDirectiveHistoryResponse, ApplicationError>
    {
        use crate::application::dto::runtime::{
            RuntimeDirectiveHistoryItem, RuntimeDirectiveHistoryResponse,
        };

        let normalized = normalize_workdir(&workdir)?;
        let workdir_path = std::path::Path::new(&normalized);

        let episodes = experience_store::load_recent_episodes(workdir_path, 500).await;

        // directive_id 기준 그룹화
        let mut directive_map: std::collections::HashMap<
            String,
            Vec<&experience_store::EpisodeRecord>,
        > = std::collections::HashMap::new();
        for ep in &episodes {
            let key = ep
                .directive_id
                .clone()
                .unwrap_or_else(|| ep.work_id.clone());
            directive_map.entry(key).or_default().push(ep);
        }

        let mut items: Vec<RuntimeDirectiveHistoryItem> = directive_map
            .into_iter()
            .map(|(directive_id, eps)| {
                let episode_count = eps.len() as u32;
                let success_count = eps.iter().filter(|ep| ep.outcome.is_success()).count() as u32;
                let failure_count = episode_count - success_count;
                // task_title에서 지시 미리보기 (첫 번째 에피소드 기준)
                let instruction_preview = eps
                    .first()
                    .map(|ep| {
                        let title = ep.task_title.as_str();
                        if title.chars().count() > 80 {
                            let truncated: String = title.chars().take(80).collect();
                            format!("{}…", truncated)
                        } else {
                            title.to_string()
                        }
                    })
                    .unwrap_or_default();
                // 가장 최근 에피소드 기준 생성일 및 결과
                let (created_at, last_outcome) = eps
                    .iter()
                    .max_by(|a, b| a.created_at.cmp(&b.created_at))
                    .map(|ep| (ep.created_at.clone(), ep.outcome.to_string()))
                    .unwrap_or_default();
                RuntimeDirectiveHistoryItem {
                    directive_id,
                    instruction_preview,
                    created_at,
                    episode_count,
                    success_count,
                    failure_count,
                    last_outcome,
                }
            })
            .collect();

        // 최신 순 정렬
        items.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        items.truncate(20);

        let total = items.len();
        let workdir_str = normalized.to_string_lossy().to_string();
        Ok(RuntimeDirectiveHistoryResponse {
            workdir: workdir_str,
            items,
            total,
        })
    }

    pub async fn start(&self, workdir: String) -> Result<RuntimeSnapshot, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let paths = self.repository.resolve_paths(normalized.clone());
        let runtime_key = runtime_workdir_key(&normalized);
        let existing_logs = {
            let mut state = self.state.lock().await;
            state
                .active_runtimes
                .retain(|_, runtime| !runtime.join_handle.is_finished());
            let existing = state.active_runtimes.get(&runtime_key).and_then(|active| {
                (!active.join_handle.is_finished()).then_some(active.logs.clone())
            });
            if existing.is_some() {
                state.last_active_workdir = Some(runtime_key.clone());
            }
            existing
        };
        if let Some(logs) = existing_logs {
            let snapshot = self
                .snapshot_for_workdir(normalized.clone(), &paths, Some(logs), None, true)
                .await?;
            return Ok(snapshot);
        }

        if !self.repository.workspace_exists(&normalized).await {
            return Err(ApplicationError::Validation(
                "워크스페이스가 초기화되지 않았습니다. 먼저 Runtime 초기화를 실행해 주세요."
                    .to_string(),
            ));
        }

        if self
            .repository
            .sync_workspace_templates_if_needed(normalized.clone())
            .await?
        {
            let workdir_string = normalized.to_string_lossy().to_string();
            push_log_message(
                &self.push_tx,
                &workdir_string,
                "stdout",
                "[workspace-sync] 런타임 템플릿 업데이트를 감지해 .agentCompany 문서를 자동 동기화했습니다 (data preserved).",
            );
            self.trigger_rag_reindex_for_domain(normalized.clone(), None);
        }

        self.ensure_fixed_orchestrator_agent(&runtime_key).await?;
        let tasks = self.repository.read_tasks(&paths).await?;
        let guideline_path = runtime_guideline_path_for_paths(&paths);
        let guideline_content = read_runtime_guideline_content(&paths).await?;

        let runtime_state = RuntimeStateFile {
            status: "running".to_string(),
            updated_at: Utc::now().to_rfc3339(),
            active_workdir: normalized.to_string_lossy().to_string(),
            started_at: Some(Utc::now().to_rfc3339()),
            guideline_path: Some(guideline_path.to_string_lossy().to_string()),
            processed_events: Some(0),
            pid: Some(std::process::id()),
            stage_message_generation_enabled: Some(self.llm.is_enabled()),
            stage_message_model: Some(self.llm.model_name()),
            role_prompt_version: Some(ROLE_PROMPT_VERSION.to_string()),
            stopped_at: None,
            reason: None,
        };

        self.repository
            .write_runtime_state(&paths, &runtime_state)
            .await?;

        let logs = Arc::new(RwLock::new(LogBuffers::default()));
        let (stop_tx, stop_rx) = oneshot::channel::<String>();

        let loop_repo = self.repository.clone();
        let loop_llm = self.llm.clone();
        let loop_push_tx = self.push_tx.clone();
        let loop_execution_state = self.state.clone();
        let loop_paths = paths.clone();
        let loop_workdir = normalized.clone();
        let loop_config = self.config.clone();
        let loop_logs = logs.clone();

        // 이 루프 전용 Notify 생성 및 등록
        let loop_wakeup = Arc::new(Notify::new());
        {
            let mut wakeups = self.loop_wakeups.lock().await;
            wakeups.insert(runtime_key.clone(), loop_wakeup.clone());
        }
        let loop_wakeups_ref = self.loop_wakeups.clone();
        let wakeup_cleanup_key = runtime_key.clone();

        let join_handle = tokio::spawn(async move {
            run_runtime_loop(RuntimeLoopArgs {
                repository: loop_repo,
                llm: loop_llm,
                push_tx: loop_push_tx,
                execution_state: loop_execution_state,
                paths: loop_paths,
                workdir: loop_workdir,
                logs: loop_logs,
                config: loop_config,
                guideline_content,
                tasks,
                stop_rx,
                loop_wakeup,
            })
            .await;
            // 루프 종료 시 wakeup 항목 정리
            loop_wakeups_ref.lock().await.remove(&wakeup_cleanup_key);
        });

        {
            let mut state = self.state.lock().await;
            state.active_runtimes.insert(
                runtime_key.clone(),
                ActiveRuntime {
                    stop_tx: Some(stop_tx),
                    join_handle,
                    logs: logs.clone(),
                },
            );
            state.last_active_workdir = Some(runtime_key);
        }

        let snapshot = self
            .snapshot_for_workdir(normalized.clone(), &paths, Some(logs), None, true)
            .await?;

        self.broadcast_snapshot(&normalized, &snapshot);
        Ok(snapshot)
    }

    pub async fn stop(&self, workdir: Option<String>) -> Result<RuntimeSnapshot, ApplicationError> {
        let requested = match workdir {
            Some(value) if !value.trim().is_empty() => Some(normalize_workdir(&value)?),
            _ => None,
        };
        if let Some(requested_workdir) = requested {
            let requested_key = runtime_workdir_key(&requested_workdir);
            let (active, command_cancels) = {
                let mut state = self.state.lock().await;
                state
                    .active_runtimes
                    .retain(|_, runtime| !runtime.join_handle.is_finished());
                let active = state.active_runtimes.remove(&requested_key);
                let mut command_cancels = Vec::<(String, oneshot::Sender<String>)>::new();
                if active.is_some() {
                    let mut remove_ids = Vec::<String>::new();
                    for (request_id, command) in state.active_commands.iter_mut() {
                        if runtime_workdir_key(&command.runtime_workdir) != requested_key {
                            continue;
                        }

                        if let Some(cancel_tx) = command.cancel_tx.take() {
                            command_cancels.push((request_id.clone(), cancel_tx));
                        }
                        remove_ids.push(request_id.clone());
                    }
                    for request_id in remove_ids {
                        state.active_commands.remove(&request_id);
                    }
                }
                if state.last_active_workdir.as_deref() == Some(requested_key.as_str()) {
                    state.last_active_workdir = state
                        .active_runtimes
                        .iter()
                        .find(|(_, runtime)| !runtime.join_handle.is_finished())
                        .map(|(workdir, _)| workdir.clone());
                }
                (active, command_cancels)
            };

            for (request_id, cancel_tx) in command_cancels {
                let _ = cancel_tx.send(format!(
                    "RUNTIME_STOP_REQUESTED(workdir={}, requestId={})",
                    requested_key, request_id
                ));
            }

            if let Some(mut active_runtime) = active {
                if let Some(stop_tx) = active_runtime.stop_tx.take() {
                    let _ = stop_tx.send("SIGINT".to_string());
                }

                if let Err(join_err) = active_runtime.join_handle.await {
                    error!("runtime join error: {}", join_err);
                }
            }

            let paths = self.repository.resolve_paths(requested_workdir.clone());
            let snapshot = self
                .snapshot_for_workdir(requested_workdir.clone(), &paths, None, None, false)
                .await?;
            self.broadcast_snapshot(&requested_workdir, &snapshot);
            return Ok(snapshot);
        }

        let (targets, response_target, runtimes_to_stop, command_cancels) = {
            let mut state = self.state.lock().await;
            state
                .active_runtimes
                .retain(|_, runtime| !runtime.join_handle.is_finished());
            let running_keys: Vec<String> = state
                .active_runtimes
                .iter()
                .filter(|(_, runtime)| !runtime.join_handle.is_finished())
                .map(|(workdir, _)| workdir.clone())
                .collect();
            let mut running_keys = running_keys;
            running_keys.sort();
            if running_keys.is_empty() {
                return Ok(empty_runtime_snapshot());
            }

            let response_target = state
                .last_active_workdir
                .clone()
                .filter(|value| running_keys.iter().any(|key| key == value))
                .or_else(|| running_keys.first().cloned());

            let target_set: HashSet<String> = running_keys.iter().cloned().collect();
            let mut runtimes = Vec::new();
            for key in &running_keys {
                if let Some(runtime) = state.active_runtimes.remove(key) {
                    runtimes.push(runtime);
                }
            }
            let mut command_cancels = Vec::<(String, oneshot::Sender<String>)>::new();
            let mut remove_ids = Vec::<String>::new();
            for (request_id, command) in state.active_commands.iter_mut() {
                let command_workdir_key = runtime_workdir_key(&command.runtime_workdir);
                if !target_set.contains(&command_workdir_key) {
                    continue;
                }

                if let Some(cancel_tx) = command.cancel_tx.take() {
                    command_cancels.push((request_id.clone(), cancel_tx));
                }
                remove_ids.push(request_id.clone());
            }
            for request_id in remove_ids {
                state.active_commands.remove(&request_id);
            }
            state.last_active_workdir = state
                .active_runtimes
                .iter()
                .find(|(_, runtime)| !runtime.join_handle.is_finished())
                .map(|(workdir, _)| workdir.clone());

            (running_keys, response_target, runtimes, command_cancels)
        };

        for (request_id, cancel_tx) in command_cancels {
            let _ = cancel_tx.send(format!("RUNTIME_STOP_ALL(requestId={})", request_id));
        }

        for mut active_runtime in runtimes_to_stop {
            if let Some(stop_tx) = active_runtime.stop_tx.take() {
                let _ = stop_tx.send("SIGINT".to_string());
            }

            if let Err(join_err) = active_runtime.join_handle.await {
                error!("runtime join error: {}", join_err);
            }
        }

        let mut response_snapshot: Option<RuntimeSnapshot> = None;
        for target_key in targets {
            let target = PathBuf::from(target_key.clone());
            let paths = self.repository.resolve_paths(target.clone());
            let snapshot = self
                .snapshot_for_workdir(target.clone(), &paths, None, None, false)
                .await?;
            self.broadcast_snapshot(&target, &snapshot);
            if response_snapshot.is_none()
                && response_target.as_deref() == Some(target_key.as_str())
            {
                response_snapshot = Some(snapshot);
            }
        }

        Ok(response_snapshot.unwrap_or_else(empty_runtime_snapshot))
    }

    pub async fn command(
        &self,
        workdir: String,
        agent_id: String,
        provider: String,
        language: Option<String>,
        command: String,
    ) -> Result<RuntimeCommandResponse, ApplicationError> {
        let normalized_workdir = normalize_workdir(&workdir)?;
        if !normalized_workdir.exists() {
            return Err(ApplicationError::NotFound(format!(
                "workdir를 찾을 수 없습니다: {}",
                normalized_workdir.to_string_lossy()
            )));
        }

        if !normalized_workdir.is_dir() {
            return Err(ApplicationError::Validation(format!(
                "workdir는 디렉토리여야 합니다: {}",
                normalized_workdir.to_string_lossy()
            )));
        }

        if agent_id.trim().is_empty() {
            return Err(ApplicationError::Validation(
                "agent는 비어있지 않은 문자열이어야 합니다.".to_string(),
            ));
        }

        let paths = self.repository.resolve_paths(normalized_workdir.clone());
        let workdir_key = runtime_workdir_key(&normalized_workdir);
        let settings = self.repository.read_user_agents().await?;
        let agents = settings
            .workdirs
            .get(workdir_key.as_str())
            .cloned()
            .unwrap_or_default();
        if agents.is_empty() {
            return Err(ApplicationError::Validation(
                "현재 workdir에 등록된 에이전트가 없습니다. 에이전트를 먼저 생성해 주세요."
                    .to_string(),
            ));
        }
        let resolved_agent = resolve_runtime_agent(&agents, &agent_id)?
            .cloned()
            .ok_or_else(|| {
                ApplicationError::Validation(format!(
                    "agent가 현재 workdir 에이전트 목록에 없습니다: {}",
                    agent_id.trim()
                ))
            })?;

        let operating_mode = read_operating_mode_from_config(&paths).await?;
        let live_state = self.repository.read_live_state_value(&paths).await?;
        let current_stage = infer_runtime_stage(live_state.as_ref())?;
        let active_task = live_state
            .as_ref()
            .and_then(|value| value.get("activeTask"))
            .and_then(|value| serde_json::from_value::<WorkTask>(value.clone()).ok());
        let allowed_levels = allowed_command_org_levels(&current_stage, &operating_mode)?;
        if !allowed_levels
            .iter()
            .any(|level| *level == resolved_agent.org_level)
        {
            return Err(ApplicationError::Validation(format!(
                "현재 stage({})에서는 orgLevel={} 명령 실행이 허용되지 않습니다. 허용: {}",
                current_stage,
                resolved_agent.org_level,
                allowed_levels.join("|")
            )));
        }

        let provider_binary = resolve_provider_binary(&provider)?;
        if resolved_agent.r#type != provider_binary {
            return Err(ApplicationError::Validation(format!(
                "agent type/provider 불일치: agentType={}, provider={}",
                resolved_agent.r#type, provider_binary
            )));
        }
        let execution_settings =
            normalize_runtime_user_settings(self.repository.read_user_settings().await?).execution;
        let normalized_language =
            validate_optional_language(language).map_err(ApplicationError::Validation)?;
        let command_with_language = build_agent_instruction(
            &command,
            InstructionPolicyContext {
                org_level: resolved_agent.org_level.as_str(),
                stage: current_stage.as_str(),
                language: normalized_language.as_deref(),
                agent_type: Some(resolved_agent.r#type.as_str()),
            },
        );
        let estimated_input_tokens = reporting::estimate_input_tokens(&command_with_language);
        let prompt_chars = command_with_language.chars().count();
        let workdir_for_telemetry = normalized_workdir.to_string_lossy().to_string();
        let work_id_for_telemetry = active_task
            .as_ref()
            .map(|task| task.work_id.clone())
            .unwrap_or_else(|| "manual-command".to_string());
        let active_work_id_for_command = active_task.as_ref().map(|task| task.work_id.clone());
        let risk_level_for_telemetry = active_task
            .as_ref()
            .map(normalize_task_risk)
            .unwrap_or_else(|| RISK_LEVEL_UNKNOWN.to_string());
        let policy_hash = read_policy_hash_for_paths(&paths).await?;
        if let Err(err) = reporting::append_stage_input_token_metric(
            &paths,
            &workdir_for_telemetry,
            &work_id_for_telemetry,
            &current_stage,
            &resolved_agent.id,
            &resolved_agent.org_level,
            &provider_binary,
            &operating_mode,
            &risk_level_for_telemetry,
            &policy_hash,
            estimated_input_tokens,
            prompt_chars,
            self.config.metrics_max_entries,
        )
        .await
        {
            warn!(
                "failed to append manual stage.input.tokens metric event: {}",
                err
            );
        }
        let cli_args = resolve_cli_args(
            &provider_binary,
            &command_with_language,
            &execution_settings,
            None, // 수동 stage 실행은 정적 system prompt 사용
        )?;
        let request_id = format!("req-{}", uuid::Uuid::new_v4());
        let timeout_ms = resolve_cli_timeout_ms(&execution_settings);
        let (cancel_tx, cancel_rx) = oneshot::channel::<String>();

        let push_tx = self.push_tx.clone();
        let workdir_for_task = normalized_workdir;
        let stream_agent_for_task = resolved_agent.id.clone();
        let org_level_for_telemetry = resolved_agent.org_level.clone();
        let provider_for_task = provider_binary;
        let provider_for_telemetry = provider_for_task.clone();
        let request_id_for_task = request_id.clone();
        let state_for_task = self.state.clone();
        let token_telemetry = Some(command_execution::CommandTokenTelemetry {
            paths: paths.clone(),
            workdir: workdir_for_telemetry,
            work_id: work_id_for_telemetry,
            stage: current_stage.clone(),
            agent_id: stream_agent_for_task.clone(),
            org_level: org_level_for_telemetry,
            provider: provider_for_telemetry,
            operating_mode: operating_mode.clone(),
            risk_level: risk_level_for_telemetry,
            policy_hash,
            estimated_input_tokens,
            prompt_chars,
            metrics_max_entries: self.config.metrics_max_entries,
        });

        {
            let mut state = self.state.lock().await;
            state.active_commands.insert(
                request_id.clone(),
                ActiveCommand {
                    runtime_workdir: workdir_for_task.clone(),
                    work_id: active_work_id_for_command.clone(),
                    agent: stream_agent_for_task.clone(),
                    cancel_tx: Some(cancel_tx),
                },
            );
        }

        tokio::spawn(async move {
            let _ = command_execution::execute_agent_command(
                command_execution::ExecuteAgentCommandArgs {
                    push_tx,
                    workdir: workdir_for_task,
                    stream_agent: stream_agent_for_task,
                    command_label: "manual-command".to_string(),
                    provider_binary: provider_for_task,
                    request_id: request_id_for_task,
                    cli_args,
                    timeout_ms,
                    cancel_rx,
                    execution_state: state_for_task,
                    stdout_capture_path: None, // 수동 명령 실행은 파일 캡처 없음
                    log_tail_path: None,       // 수동 명령은 터미널 로그 파일에 기록하지 않음
                    token_telemetry,
                },
            )
            .await;
        });

        Ok(RuntimeCommandResponse {
            ok: true,
            request_id: request_id.clone(),
        })
    }

    pub async fn cancel_command(
        &self,
        workdir: String,
        agent_id: String,
        request_id: String,
    ) -> Result<RuntimeCommandResponse, ApplicationError> {
        let normalized_workdir = normalize_workdir(&workdir)?;
        let normalized_agent = normalize_agent_field(&agent_id, "agent")?;
        let normalized_request_id = normalize_agent_field(&request_id, "requestId")?;
        let workdir_key = runtime_workdir_key(&normalized_workdir);

        let settings = self.repository.read_user_agents().await?;
        let agents = settings
            .workdirs
            .get(workdir_key.as_str())
            .cloned()
            .unwrap_or_default();
        let resolved_agent_id = resolve_runtime_agent(&agents, &normalized_agent)?
            .map(|agent| agent.id.clone())
            .ok_or_else(|| {
                ApplicationError::NotFound(format!(
                    "요청한 에이전트를 찾을 수 없습니다: {}",
                    normalized_agent
                ))
            })?;

        let cancel_tx = {
            let mut state = self.state.lock().await;
            let Some(active_command) = state.active_commands.get_mut(&normalized_request_id) else {
                return Err(ApplicationError::NotFound(format!(
                    "실행 중인 명령을 찾을 수 없습니다: {}",
                    normalized_request_id
                )));
            };

            if runtime_workdir_key(&active_command.runtime_workdir) != workdir_key
                || active_command.agent != resolved_agent_id
            {
                return Err(ApplicationError::NotFound(format!(
                    "요청한 에이전트 명령을 찾을 수 없습니다: {}",
                    normalized_request_id
                )));
            }

            active_command.cancel_tx.take().ok_or_else(|| {
                ApplicationError::Validation("이미 취소 요청이 전송된 명령입니다.".to_string())
            })?
        };

        cancel_tx
            .send("API_CANCEL_REQUEST".to_string())
            .map_err(|_| ApplicationError::Validation("이미 종료된 명령입니다.".to_string()))?;
        push_agent_stream_message(
            &self.push_tx,
            &runtime_workdir_key(&normalized_workdir),
            &resolved_agent_id,
            &normalized_request_id,
            "system",
            "취소 요청 수신: source=api endpoint=/api/runtime/command/cancel".to_string(),
        );

        Ok(RuntimeCommandResponse {
            ok: true,
            request_id: normalized_request_id,
        })
    }

    async fn runtime_status_and_logs(
        &self,
        workdir: &Path,
    ) -> (bool, Option<Arc<RwLock<LogBuffers>>>) {
        let mut state = self.state.lock().await;
        state
            .active_runtimes
            .retain(|_, runtime| !runtime.join_handle.is_finished());
        if state
            .last_active_workdir
            .as_ref()
            .is_some_and(|value| !state.active_runtimes.contains_key(value))
        {
            state.last_active_workdir = None;
        }
        let key = runtime_workdir_key(workdir);
        let logs = state
            .active_runtimes
            .get(&key)
            .and_then(|active| (!active.join_handle.is_finished()).then_some(active.logs.clone()));
        if logs.is_some() {
            state.last_active_workdir = Some(key);
            return (true, logs);
        }
        (false, None)
    }

    async fn reconcile_always_on_runtimes(&self, configured_workdirs: &[String]) {
        let mut desired_keys = HashSet::<String>::new();

        for configured in configured_workdirs {
            let normalized = match normalize_workdir(configured) {
                Ok(value) => value,
                Err(err) => {
                    warn!(
                        "invalid workdir in runtime settings ({}): {}",
                        configured, err
                    );
                    continue;
                }
            };

            let key = runtime_workdir_key(&normalized);
            if !desired_keys.insert(key.clone()) {
                continue;
            }

            if !self.repository.workspace_exists(&normalized).await {
                continue;
            }

            if let Err(err) = self.start(key.clone()).await {
                warn!("failed to start always-on runtime ({}): {}", key, err);
            }
        }

        let running_keys = {
            let mut state = self.state.lock().await;
            state
                .active_runtimes
                .retain(|_, runtime| !runtime.join_handle.is_finished());
            if state
                .last_active_workdir
                .as_ref()
                .is_some_and(|value| !state.active_runtimes.contains_key(value))
            {
                state.last_active_workdir = None;
            }
            state.active_runtimes.keys().cloned().collect::<Vec<_>>()
        };

        for running_key in running_keys {
            if desired_keys.contains(&running_key) {
                continue;
            }

            if let Err(err) = self.stop(Some(running_key.clone())).await {
                warn!(
                    "failed to stop runtime after settings removal ({}): {}",
                    running_key, err
                );
            }
        }
    }

    async fn snapshot_for_workdir(
        &self,
        workdir: PathBuf,
        paths: &RuntimePaths,
        log_buffers: Option<Arc<RwLock<LogBuffers>>>,
        force_workdir: Option<String>,
        is_running: bool,
    ) -> Result<RuntimeSnapshot, ApplicationError> {
        let initialized = self.repository.workspace_exists(workdir.as_path()).await;
        let runtime_state = self.repository.read_runtime_state_value(paths).await?;
        let live_state = self.repository.read_live_state_value(paths).await?;
        let events = self
            .repository
            .read_events_tail(paths, self.config.events_tail_limit)
            .await?;

        let (stdout, stderr) = if let Some(buffers) = log_buffers {
            let read = buffers.read().await;
            (read.stdout_vec(), read.stderr_vec())
        } else {
            (vec![], vec![])
        };

        let tasks = self.repository.read_tasks(paths).await.unwrap_or_default();

        Ok(RuntimeSnapshot {
            workdir: Some(force_workdir.unwrap_or_else(|| workdir.to_string_lossy().to_string())),
            initialized,
            is_running,
            runtime_state,
            live_state,
            events,
            stdout,
            stderr,
            tasks,
        })
    }

    fn broadcast_snapshot(&self, workdir: &Path, snapshot: &RuntimeSnapshot) {
        let envelope = build_envelope("runtime:snapshot", snapshot);
        if let Ok(payload) = serde_json::to_value(envelope) {
            let _ = self.push_tx.send(WsPushEvent {
                workdir: Some(workdir.to_string_lossy().to_string()),
                payload,
            });
        }
    }

    pub fn build_connected_message(&self, workdir: Option<String>) -> Value {
        serde_json::to_value(build_envelope(
            "runtime:connected",
            serde_json::json!({ "workdir": workdir }),
        ))
        .unwrap_or_else(|_| serde_json::json!({}))
    }

    pub fn build_subscribed_message(&self, workdir: Option<String>) -> Value {
        serde_json::to_value(build_envelope(
            "runtime:subscribed",
            serde_json::json!({ "workdir": workdir }),
        ))
        .unwrap_or_else(|_| serde_json::json!({}))
    }

    fn push_directive_message(
        &self,
        workdir: &str,
        directive_id: &str,
        status: &str,
        event_type: &str,
        message: &str,
    ) {
        let payload = json!({
            "directiveId": directive_id,
            "status": status,
            "eventType": event_type,
            "message": message,
            "workdir": workdir,
            "timestamp": Utc::now().to_rfc3339(),
        });
        let envelope = build_envelope("runtime:directive", payload);
        if let Ok(value) = serde_json::to_value(envelope) {
            let _ = self.push_tx.send(WsPushEvent {
                workdir: Some(workdir.to_string()),
                payload: value,
            });
        }
    }

    fn push_scaling_message(&self, payload: RuntimeScalingSocketPayload, workdir: Option<&str>) {
        let envelope = build_envelope("runtime:scaling", payload);
        if let Ok(value) = serde_json::to_value(envelope) {
            let _ = self.push_tx.send(WsPushEvent {
                workdir: workdir.map(|value| value.to_string()),
                payload: value,
            });
        }
    }

    async fn broadcast_org_chart_message(&self, workdir: &str) {
        let response = match self.org_chart(workdir.to_string()).await {
            Ok(value) => value,
            Err(error) => {
                warn!("failed to broadcast runtime:org_chart: {}", error);
                return;
            }
        };

        let envelope = build_envelope("runtime:org_chart", response);
        if let Ok(payload) = serde_json::to_value(envelope) {
            let _ = self.push_tx.send(WsPushEvent {
                workdir: Some(workdir.to_string()),
                payload,
            });
        }
    }

    pub fn build_error_message(&self, message: impl Into<String>) -> Value {
        let request_id = format!("req-{}", uuid::Uuid::new_v4());
        let payload = RuntimeErrorPayload {
            error_code: "TRANSPORT_ERROR".to_string(),
            message: message.into(),
            request_id: request_id.clone(),
        };

        serde_json::to_value(build_envelope("runtime:error", payload))
            .unwrap_or_else(|_| serde_json::json!({}))
    }
}

async fn load_guideline_roles(
    roles_dir: &Path,
) -> Result<Vec<RuntimeAgentGuidelineRoleItem>, ApplicationError> {
    if !roles_dir.exists() {
        return Ok(vec![]);
    }

    let mut files = Vec::new();
    let mut entries = fs::read_dir(roles_dir).await?;
    while let Some(entry) = entries.next_entry().await? {
        let path = entry.path();
        let is_markdown = path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext.eq_ignore_ascii_case("md"))
            .unwrap_or(false);
        if !is_markdown {
            continue;
        }

        let stem = path
            .file_stem()
            .and_then(|value| value.to_str())
            .unwrap_or_default()
            .to_lowercase();
        if stem == "readme" || stem == "role-template" {
            continue;
        }

        files.push(path);
    }

    files.sort();

    let mut roles = Vec::new();
    for path in files {
        let raw = fs::read_to_string(&path).await?;
        let parsed = parse_role_guideline_content(&raw);
        let role_name = match parsed.role_name {
            Some(value) => value,
            None => path
                .file_stem()
                .and_then(|value| value.to_str())
                .unwrap_or_default()
                .trim()
                .to_string(),
        };
        if role_name.is_empty() {
            continue;
        }

        let org_level = match parsed.org_level {
            Some(value) => normalize_org_level(&value)?,
            None => infer_org_level_from_role_name(&role_name),
        };

        roles.push(RuntimeAgentGuidelineRoleItem {
            role_name,
            org_level,
            source_path: path.to_string_lossy().to_string(),
        });
    }

    Ok(roles)
}

#[derive(Debug, Default)]
struct ParsedRoleGuideline {
    role_name: Option<String>,
    org_level: Option<String>,
}

fn parse_role_guideline_content(content: &str) -> ParsedRoleGuideline {
    let mut parsed = ParsedRoleGuideline::default();
    let mut section = "";

    for raw_line in content.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }

        if line.starts_with("## ") {
            section = match line {
                "## Role Name" => "role_name",
                "## Org Level" => "org_level",
                _ => "",
            };
            continue;
        }

        if section.is_empty() {
            continue;
        }

        let normalized = line.trim_matches('`').trim().to_string();
        if normalized.is_empty() {
            continue;
        }

        if section == "role_name" && parsed.role_name.is_none() {
            parsed.role_name = Some(normalized);
            continue;
        }

        if section == "org_level" && parsed.org_level.is_none() {
            parsed.org_level = Some(normalized);
        }
    }

    parsed
}

fn default_guideline_roles() -> Vec<RuntimeAgentGuidelineRoleItem> {
    vec![
        RuntimeAgentGuidelineRoleItem {
            role_name: "strategy-orchestrator".to_string(),
            org_level: "orchestrator".to_string(),
            source_path: "knowledge-base/agents/roles/strategy-chief.md".to_string(),
        },
        RuntimeAgentGuidelineRoleItem {
            role_name: "implementation-worker".to_string(),
            org_level: "worker".to_string(),
            source_path: "knowledge-base/agents/roles/implementation-engineer.md".to_string(),
        },
        RuntimeAgentGuidelineRoleItem {
            role_name: "data-analyst".to_string(),
            org_level: "worker".to_string(),
            source_path: "knowledge-base/agents/roles/data-analyst.md".to_string(),
        },
        RuntimeAgentGuidelineRoleItem {
            role_name: "rag-engineer".to_string(),
            org_level: "worker".to_string(),
            source_path: "knowledge-base/agents/roles/rag-engineer.md".to_string(),
        },
    ]
}

fn infer_runtime_stage(live_state: Option<&Value>) -> Result<String, ApplicationError> {
    let Some(live_state) = live_state else {
        return Ok("PLAN".to_string());
    };

    let status = live_state
        .get("activeTask")
        .and_then(|value| value.get("status"))
        .and_then(Value::as_str)
        .unwrap_or("pending");
    normalize_runtime_stage_from_status(status)
}

fn normalize_runtime_stage_from_status(status: &str) -> Result<String, ApplicationError> {
    let normalized = status.trim().to_lowercase();
    if normalized.is_empty() {
        return Ok("PLAN".to_string());
    }

    match normalized.as_str() {
        "planning" | "draft" | "planned" | "pending" => Ok("PLAN".to_string()),
        "working" | "in-progress" | "work" => Ok("WORK".to_string()),
        "reviewing" | "review" => Ok("REVIEW".to_string()),
        "compounding" | "done" | "completed" | "compound" | "archived" => {
            Ok("COMPOUND".to_string())
        }
        "solo_executing" => Ok("SOLO_EXECUTE".to_string()),
        _ => Err(ApplicationError::Validation(format!(
            "지원하지 않는 runtime task status입니다: {}",
            status
        ))),
    }
}

async fn append_metrics_event(
    paths: &RuntimePaths,
    event: Value,
    max_entries: usize,
) -> Result<(), ApplicationError> {
    reporting::append_metrics_event(paths, event, max_entries).await
}

fn directives_path(paths: &RuntimePaths) -> PathBuf {
    paths.company_dir.join("tasks").join("directives.json")
}

async fn read_directive_records_for_paths(
    paths: &RuntimePaths,
) -> Result<Vec<DirectiveRecord>, ApplicationError> {
    let path = directives_path(paths);
    if !path.exists() {
        return Ok(vec![]);
    }

    let raw = fs::read_to_string(path).await?;
    let parsed = serde_json::from_str::<Vec<DirectiveRecord>>(&raw).unwrap_or_default();
    Ok(parsed)
}

async fn write_directive_records_for_paths(
    paths: &RuntimePaths,
    directives: &[DirectiveRecord],
) -> Result<(), ApplicationError> {
    let path = directives_path(paths);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).await?;
    }
    let encoded = serde_json::to_string_pretty(directives)?;
    fs::write(path, format!("{encoded}\n")).await?;
    Ok(())
}

async fn write_tasks_with_merge(
    repository: &Arc<dyn RuntimeRepository>,
    paths: &RuntimePaths,
    updates: &[WorkTask],
) -> Result<(), ApplicationError> {
    let current = repository.read_tasks(paths).await?;
    if current.is_empty() {
        repository.write_tasks(paths, updates).await?;
        return Ok(());
    }

    let mut update_by_work_id: HashMap<String, WorkTask> = updates
        .iter()
        .map(|task| (task.work_id.clone(), task.clone()))
        .collect();
    let mut merged = Vec::<WorkTask>::with_capacity(current.len().max(updates.len()));

    for task in current {
        if let Some(updated) = update_by_work_id.remove(&task.work_id) {
            merged.push(updated);
        } else {
            merged.push(task);
        }
    }

    for task in updates {
        if let Some(updated) = update_by_work_id.remove(&task.work_id) {
            merged.push(updated);
        }
    }

    repository.write_tasks(paths, &merged).await?;
    Ok(())
}

#[derive(Debug, Clone)]
struct AutoFollowUpRegistrationResult {
    directive_id: String,
    work_id: String,
}

fn next_follow_up_work_id(tasks: &[WorkTask], source_work_id: &str) -> String {
    let base = format!(
        "{}-follow-up-{}",
        source_work_id,
        work_id_timestamp_suffix()
    );
    if !tasks.iter().any(|task| task.work_id == base) {
        return base;
    }

    let mut index = 2usize;
    loop {
        let candidate = format!("{}-{}", base, index);
        if !tasks.iter().any(|task| task.work_id == candidate) {
            return candidate;
        }
        index += 1;
    }
}

#[allow(clippy::too_many_arguments)]
async fn register_auto_compound_follow_up_directive(
    repository: &Arc<dyn RuntimeRepository>,
    paths: &RuntimePaths,
    workdir: &str,
    source_task: &WorkTask,
    operating_mode: &str,
    policy_hash: &str,
    follow_up_draft: &str,
    metrics_max_entries: usize,
) -> Result<Option<AutoFollowUpRegistrationResult>, ApplicationError> {
    let mut directives = read_directive_records_for_paths(paths).await?;
    if has_follow_up_directive_record(&directives, &source_task.work_id) {
        return Ok(None);
    }

    let task_title = build_task_title_from_instruction(follow_up_draft);
    let mut structured_fields = parse_directive_structured_fields(follow_up_draft, &task_title);
    structured_fields = enforce_feature_development_structured_fields(structured_fields);
    validate_required_structured_fields(&structured_fields)?;
    let directive_dod = build_directive_based_dod(&structured_fields, true);
    let structured_fields_for_record =
        (!structured_fields.is_empty()).then_some(structured_fields.clone());

    let now = Utc::now().to_rfc3339();
    let due_by = (Utc::now() + chrono::Duration::hours(24)).to_rfc3339();
    let directive_id = format!("directive-auto-follow-up-{}", uuid::Uuid::new_v4());
    let risk_level = source_task
        .risk_level
        .clone()
        .unwrap_or_else(|| normalize_task_risk(source_task));

    directives.insert(
        0,
        DirectiveRecord {
            directive_id: directive_id.clone(),
            workdir: workdir.to_string(),
            issued_by: "system-auto-follow-up".to_string(),
            instruction: follow_up_draft.to_string(),
            structured_fields: structured_fields_for_record,
            priority: "high".to_string(),
            operating_mode: operating_mode.to_string(),
            risk_level: risk_level.clone(),
            status: DIRECTIVE_STATUS_ROUTED.to_string(),
            target_chiefs: vec![source_task.assignee.clone()],
            due_by: due_by.clone(),
            created_at: now.clone(),
            updated_at: now.clone(),
        },
    );
    write_directive_records_for_paths(paths, &directives).await?;

    let mut tasks = repository.read_tasks(paths).await?;
    let work_id = next_follow_up_work_id(&tasks, &source_task.work_id);
    tasks.push(WorkTask {
        work_id: work_id.clone(),
        title: task_title.clone(),
        dod: directive_dod,
        goal: structured_fields.goal.clone(),
        target_files: structured_fields.target_files.clone(),
        verification_commands: structured_fields.verification_commands.clone(),
        non_goals: structured_fields.non_goals.clone(),
        work_execution_mode: Some("single".to_string()),
        assignee: source_task.assignee.clone(),
        status: "pending".to_string(),
        directive_id: Some(directive_id.clone()),
        risk_level: Some(risk_level.clone()),
        due_by: Some(due_by),
        execution_mode: None,
    });
    write_tasks_with_merge(repository, paths, &tasks).await?;

    if let Err(err) = append_auto_approval_events(
        paths,
        workdir,
        &directive_id,
        &work_id,
        operating_mode,
        &risk_level,
        policy_hash,
        &source_task.assignee,
        "system-auto-follow-up",
        metrics_max_entries,
    )
    .await
    {
        warn!(
            "auto follow-up approval event append failed (directiveId={}, workId={}): {}",
            directive_id, work_id, err
        );
    }

    let _ = append_metrics_event(
        paths,
        json!({
            "eventType": "directive.auto-follow-up.created",
            "timestamp": Utc::now().to_rfc3339(),
            "workdir": workdir,
            "directiveId": directive_id,
            "workId": work_id,
            "originWorkId": source_task.work_id,
            "operatingMode": operating_mode,
            "riskLevel": risk_level,
            "policyHash": policy_hash,
        }),
        metrics_max_entries,
    )
    .await;

    Ok(Some(AutoFollowUpRegistrationResult {
        directive_id,
        work_id,
    }))
}

fn extract_failure_kind_from_reason(reason: &str) -> Option<String> {
    let marker = "failureKind=";
    let index = reason.find(marker)?;
    let suffix = &reason[index + marker.len()..];
    let value = suffix
        .chars()
        .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '_' || *ch == '-')
        .collect::<String>();
    if value.is_empty() {
        None
    } else {
        normalize_failure_kind_label(&value).or(Some(value))
    }
}

fn extract_reason_codes_from_reason(reason: &str) -> Vec<String> {
    let mut seen = HashSet::<String>::new();
    let mut reason_codes = Vec::<String>::new();

    let marker = "reasonCodes=[";
    if let Some(index) = reason.find(marker) {
        let suffix = &reason[index + marker.len()..];
        if let Some(end_index) = suffix.find(']') {
            for value in suffix[..end_index]
                .split(',')
                .filter_map(normalize_reason_code_label)
            {
                if seen.insert(value.clone()) {
                    reason_codes.push(value);
                }
            }
        }
    }

    let marker = "reasonCode=";
    if let Some(index) = reason.find(marker) {
        let suffix = &reason[index + marker.len()..];
        let token = suffix
            .chars()
            .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '_' || *ch == '-')
            .collect::<String>();
        if let Some(value) = normalize_reason_code_label(&token)
            && seen.insert(value.clone())
        {
            reason_codes.push(value);
        }
    }

    if let Some(failure_kind) = extract_failure_kind_from_reason(reason)
        && seen.insert(failure_kind.clone())
    {
        reason_codes.push(failure_kind);
    }

    reason_codes
}

fn has_open_readjustment_task(tasks: &[WorkTask], source_work_id: &str) -> bool {
    let marker = format!("[READJUST:{}]", source_work_id);
    tasks
        .iter()
        .any(|task| task.title.contains(&marker) && !is_done_task_status(&task.status))
}

fn work_readjust_depth(work_id: &str) -> usize {
    work_id.matches("-readjust-").count()
}

fn resolve_max_readjust_depth() -> usize {
    env::var("AGENT_COMPANY_MAX_READJUST_DEPTH")
        .ok()
        .and_then(|value| value.parse::<usize>().ok())
        .map(|value| value.min(32))
        .unwrap_or(3)
}

fn is_readjust_depth_within_limit(source_work_id: &str, max_depth: usize) -> bool {
    work_readjust_depth(source_work_id) < max_depth
}

fn work_id_timestamp_suffix() -> String {
    Utc::now().format("%Y%m%d-%H%M%S%3f").to_string()
}

fn next_readjustment_work_id(tasks: &[WorkTask], source_work_id: &str) -> String {
    let base = format!("{}-readjust-{}", source_work_id, work_id_timestamp_suffix());
    if !tasks.iter().any(|task| task.work_id == base) {
        return base;
    }

    let mut index = 2usize;
    loop {
        let candidate = format!("{}-{}", base, index);
        if !tasks.iter().any(|task| task.work_id == candidate) {
            return candidate;
        }
        index += 1;
    }
}

fn build_readjustment_task(source: &WorkTask, new_work_id: String, reason: &str) -> WorkTask {
    let root_reason = truncate_with_ellipsis(reason, 180);
    let marker = format!("[READJUST:{}]", source.work_id);
    let title = truncate_with_ellipsis(&format!("{} {}", marker, source.title), 120);
    let fallback_due_by = (Utc::now() + chrono::Duration::hours(24)).to_rfc3339();
    let mut dod = vec![
        "기존 blocked work를 직접 보정하지 않고 새 task로 재조정한다.".to_string(),
        "프로젝트 소스 코드(.agentCompany/ 밖) 변경과 검증 결과를 남긴다.".to_string(),
        format!("실패 원인 교정: {}", root_reason),
        "실행 경로/권한/시스템 리소스를 점검한다.".to_string(),
        "동시 실행 수를 제한한 뒤 재시도한다.".to_string(),
        "복구 결과와 재실행 로그를 보고한다.".to_string(),
    ];

    if task_requires_runtime_control_split_backlog_gate(source) {
        dod.push(
            "승인 게이트 조건: runtime_control.rs 분할 백로그를 COMPOUND 후속 directive로 등록한 뒤 CYCLE_END 승인을 진행한다."
                .to_string(),
        );
    }

    WorkTask {
        work_id: new_work_id,
        title,
        dod,
        goal: source.goal.clone(),
        target_files: source.target_files.clone(),
        verification_commands: source.verification_commands.clone(),
        non_goals: source.non_goals.clone(),
        work_execution_mode: Some("single".to_string()),
        assignee: source.assignee.clone(),
        status: "pending".to_string(),
        directive_id: source.directive_id.clone(),
        risk_level: source.risk_level.clone(),
        due_by: source.due_by.clone().or(Some(fallback_due_by)),
        execution_mode: source.execution_mode.clone(),
    }
}

#[allow(clippy::too_many_arguments)]
async fn append_auto_approval_events(
    paths: &RuntimePaths,
    workdir: &str,
    directive_id: &str,
    work_id: &str,
    operating_mode: &str,
    risk_level: &str,
    policy_hash: &str,
    chief_agent_id: &str,
    ceo_actor: &str,
    max_entries: usize,
) -> Result<(), ApplicationError> {
    approval::append_auto_approval_events(
        paths,
        workdir,
        directive_id,
        work_id,
        operating_mode,
        risk_level,
        policy_hash,
        chief_agent_id,
        ceo_actor,
        max_entries,
    )
    .await
}

fn find_approval_rule<'a>(
    rules: &'a [ApprovalRuleDef],
    from_stage: &str,
    to_stage: &str,
) -> Option<&'a ApprovalRuleDef> {
    approval::find_approval_rule(rules, from_stage, to_stage)
}

fn build_approval_rules(rules: &[ApprovalRuleDef]) -> Vec<RuntimeApprovalRuleItem> {
    approval::build_approval_rules(rules)
}

async fn ensure_mode_change_cycle_boundary(
    repository: &dyn RuntimeRepository,
    paths: &RuntimePaths,
) -> Result<(), ApplicationError> {
    let tasks = repository.read_tasks(paths).await?;
    let non_pending: Vec<String> = tasks
        .iter()
        .filter(|task| !task.status.trim().eq_ignore_ascii_case("pending"))
        .take(5)
        .map(|task| format!("{}({})", task.work_id, task.status))
        .collect();

    if !non_pending.is_empty() {
        return Err(ApplicationError::Validation(format!(
            "모드 전환은 새 사이클 시작 시점에만 가능합니다. pending이 아닌 작업: {}",
            non_pending.join(", ")
        )));
    }

    Ok(())
}
async fn scan_workdir_file_candidates(workdir: &Path) -> Vec<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(workdir)
        .args(["ls-files", "--cached"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .await;

    let Ok(output) = output else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }

    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(|line| line.replace('\\', "/"))
        .take(200)
        .map(|line| line.to_string())
        .collect()
}

fn contains_any_hint(normalized: &str, hints: &[&str]) -> bool {
    hints.iter().any(|hint| normalized.contains(hint))
}
// git/worktree wrapper functions removed — now re-exported via `use self::git_worktree::*;`
// work classification wrapper functions removed — now re-exported via `use self::work_classification::*;`

fn summarize_paths(paths: &[String], max_items: usize) -> String {
    auto_stage_executor::summarize_paths(paths, max_items)
}

fn is_active_directive_status_for_follow_up(status: &str) -> bool {
    let normalized = status.trim().to_lowercase();
    normalized == DIRECTIVE_STATUS_SUBMITTED || normalized == DIRECTIVE_STATUS_ROUTED
}

fn has_follow_up_directive_record(directives: &[DirectiveRecord], work_id: &str) -> bool {
    let marker = follow_up_directive_marker(work_id).to_lowercase();
    let work_id_lower = work_id.to_lowercase();

    directives.iter().any(|directive| {
        if !is_active_directive_status_for_follow_up(&directive.status) {
            return false;
        }

        is_runtime_control_split_backlog_follow_up_instruction(
            directive.instruction.as_str(),
            work_id_lower.as_str(),
            marker.as_str(),
        )
    })
}

fn has_related_follow_up_directive_record(directives: &[DirectiveRecord], work_id: &str) -> bool {
    let marker = follow_up_directive_marker(work_id).to_lowercase();
    let work_id_lower = work_id.to_lowercase();

    directives.iter().any(|directive| {
        if !is_active_directive_status_for_follow_up(&directive.status) {
            return false;
        }

        let normalized_instruction = directive.instruction.to_lowercase();
        normalized_instruction.contains(marker.as_str())
            || (is_follow_up_instruction(directive.instruction.as_str())
                && normalized_instruction.contains(work_id_lower.as_str()))
    })
}

#[derive(Debug, Clone, Copy, Default)]
struct FollowUpDirectiveEnsureStatus {
    ready: bool,
    enqueued: bool,
}

fn find_next_runnable_task_index_for_follow_up_chain(
    tasks: &[WorkTask],
    current_index: usize,
) -> Option<usize> {
    find_next_runnable_task_index(tasks, current_index + 1).or_else(|| {
        find_next_runnable_task_index(tasks, 0).filter(|candidate| *candidate != current_index)
    })
}

#[allow(clippy::too_many_arguments)]
async fn ensure_compound_follow_up_directive(
    repository: &Arc<dyn RuntimeRepository>,
    paths: &RuntimePaths,
    workdir: &Path,
    workdir_key: &str,
    completed_work_id: &str,
    completed_work_title: &str,
    operating_mode: &str,
    completed_risk_level: &str,
    policy_hash: &str,
    logs: &Arc<RwLock<LogBuffers>>,
    push_tx: &broadcast::Sender<WsPushEvent>,
    metrics_max_entries: usize,
) -> FollowUpDirectiveEnsureStatus {
    let Some(follow_up) =
        build_compound_follow_up_suggestion(workdir, completed_work_id, completed_work_title).await
    else {
        return FollowUpDirectiveEnsureStatus::default();
    };

    let has_follow_up = match read_directive_records_for_paths(paths).await {
        Ok(directives) => has_related_follow_up_directive_record(&directives, completed_work_id),
        Err(err) => {
            let error_line = format!(
                "follow-up directive read error (workId={}): {}",
                completed_work_id, err
            );
            push_stderr(logs, error_line.clone()).await;
            push_log_message(push_tx, workdir_key, "stderr", &error_line);
            false
        }
    };
    if has_follow_up {
        return FollowUpDirectiveEnsureStatus {
            ready: true,
            enqueued: false,
        };
    }

    let follow_up_priority = if completed_risk_level == RISK_LEVEL_HIGH {
        "high"
    } else {
        "medium"
    };
    match enqueue_server_follow_up_directive(
        repository,
        paths,
        workdir_key,
        &follow_up.directive_draft,
        operating_mode,
        completed_risk_level,
        follow_up_priority,
        metrics_max_entries,
    )
    .await
    {
        Ok((directive_id, created_work_ids)) => {
            let line = format!(
                "[{}] [follow-up-auto] COMPOUND 후속 directive 자동 등록: workId={} directiveId={} workIds={}",
                Utc::now().to_rfc3339(),
                completed_work_id,
                directive_id,
                summarize_paths(&created_work_ids, 6),
            );
            push_stdout(logs, line.clone()).await;
            push_log_message(push_tx, workdir_key, "stdout", &line);
            let _ = append_metrics_event(
                paths,
                json!({
                    "eventType": "followup.auto.enqueued",
                    "timestamp": Utc::now().to_rfc3339(),
                    "workdir": workdir_key.to_string(),
                    "originWorkId": completed_work_id.to_string(),
                    "directiveId": directive_id,
                    "operatingMode": operating_mode.to_string(),
                    "riskLevel": completed_risk_level.to_string(),
                    "policyHash": policy_hash.to_string(),
                }),
                metrics_max_entries,
            )
            .await;
            FollowUpDirectiveEnsureStatus {
                ready: true,
                enqueued: true,
            }
        }
        Err(err) => {
            let message = err.to_string();
            let lower = message.to_lowercase();
            if lower.contains("유사 follow-up directive 반복 감지")
                || lower.contains("follow-up directive 반복 감지")
            {
                let line = format!(
                    "[{}] [follow-up-auto] 이미 유사 후속 directive가 있어 자동 등록을 생략했습니다: workId={} detail={}",
                    Utc::now().to_rfc3339(),
                    completed_work_id,
                    truncate_with_ellipsis(&message, 220)
                );
                push_stdout(logs, line.clone()).await;
                push_log_message(push_tx, workdir_key, "stdout", &line);
                return FollowUpDirectiveEnsureStatus {
                    ready: true,
                    enqueued: false,
                };
            }

            let line = format!(
                "follow-up auto submit failed (workId={}): {}",
                completed_work_id,
                truncate_with_ellipsis(&message, 220)
            );
            push_stderr(logs, line.clone()).await;
            push_log_message(push_tx, workdir_key, "stderr", &line);
            let _ = append_metrics_event(
                paths,
                json!({
                    "eventType": "followup.auto.failed",
                    "timestamp": Utc::now().to_rfc3339(),
                    "workdir": workdir_key.to_string(),
                    "originWorkId": completed_work_id.to_string(),
                    "operatingMode": operating_mode.to_string(),
                    "riskLevel": completed_risk_level.to_string(),
                    "policyHash": policy_hash.to_string(),
                    "reason": message,
                    "reasonCodes": ["FollowUpDirectiveSubmitFailed"],
                    "failureKind": "FollowUpDirectiveSubmitFailed",
                }),
                metrics_max_entries,
            )
            .await;
            FollowUpDirectiveEnsureStatus {
                ready: false,
                enqueued: false,
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn enqueue_server_follow_up_directive(
    repository: &Arc<dyn RuntimeRepository>,
    paths: &RuntimePaths,
    workdir_key: &str,
    instruction: &str,
    operating_mode: &str,
    risk_level: &str,
    priority: &str,
    metrics_max_entries: usize,
) -> Result<(String, Vec<String>), ApplicationError> {
    let raw_instruction = normalize_agent_field(instruction, "instruction")?;
    let task_title = build_task_title_from_instruction(&raw_instruction);
    let mut directives = read_directive_records_for_paths(paths).await?;
    if is_follow_up_instruction(&raw_instruction)
        && !parse_follow_up_repeat_confirmation(&raw_instruction)
        && let Some(repeated_directive_id) =
            find_repeated_follow_up_directive_id(&directives, &raw_instruction, &task_title)
    {
        return Err(ApplicationError::Validation(format!(
            "유사 follow-up directive 반복 감지: {}. 자동 생성은 중단합니다. 계속하려면 instruction에 `confirmRepeat: true`를 추가해 다시 제출해 주세요.",
            repeated_directive_id
        )));
    }

    let prepared = prepare_directive_instruction_from_fields(
        &raw_instruction,
        risk_level,
        parse_directive_structured_fields(&raw_instruction, &task_title),
        &[],
        None,
        false,
    )?;
    let normalized_instruction = prepared.normalized_instruction;
    let structured_fields = prepared.structured_fields;
    let directive_dod = build_directive_based_dod(&structured_fields, false);
    let structured_fields_for_record =
        (!structured_fields.is_empty()).then_some(structured_fields.clone());

    let normalized_priority = normalize_priority(priority)?;
    let normalized_risk_level = normalize_risk_level(Some(risk_level.to_string()))?;
    let normalized_operating_mode = normalize_operating_mode(operating_mode)?;

    let settings = repository.read_user_agents().await?;
    let agents = settings
        .workdirs
        .get(workdir_key)
        .cloned()
        .unwrap_or_default();
    if agents.is_empty() {
        return Err(ApplicationError::Validation(
            "현재 workdir에 등록된 에이전트가 없습니다. 에이전트를 먼저 생성해 주세요.".to_string(),
        ));
    }
    let routed_chiefs =
        resolve_directive_target_chiefs(&agents, &Vec::new(), &normalized_instruction)?;
    if routed_chiefs.is_empty() {
        return Err(ApplicationError::Validation(
            "follow-up directive를 라우팅할 chief를 찾지 못했습니다.".to_string(),
        ));
    }

    let now = Utc::now().to_rfc3339();
    let due_by = (Utc::now() + chrono::Duration::hours(24)).to_rfc3339();
    let directive_id = format!("directive-{}", uuid::Uuid::new_v4());
    directives.insert(
        0,
        DirectiveRecord {
            directive_id: directive_id.clone(),
            workdir: workdir_key.to_string(),
            issued_by: "system-auto-followup".to_string(),
            instruction: normalized_instruction.clone(),
            structured_fields: structured_fields_for_record,
            priority: normalized_priority,
            operating_mode: normalized_operating_mode.clone(),
            risk_level: normalized_risk_level.clone(),
            status: DIRECTIVE_STATUS_ROUTED.to_string(),
            target_chiefs: routed_chiefs.iter().map(|item| item.id.clone()).collect(),
            due_by: due_by.clone(),
            created_at: now.clone(),
            updated_at: now.clone(),
        },
    );
    write_directive_records_for_paths(paths, &directives).await?;

    let mut tasks = repository.read_tasks(paths).await?;
    let reports_to_map = build_effective_reports_to_map(&agents);
    let policy_hash = read_policy_hash_for_paths(paths).await?;
    let runtime_settings = normalize_runtime_user_settings(repository.read_user_settings().await?);
    let mut created_work_ids = Vec::<String>::new();

    for (index, chief) in routed_chiefs.iter().enumerate() {
        let timestamp_suffix = work_id_timestamp_suffix();
        let work_id = format!(
            "work-{}-{}-{}",
            directive_id.chars().skip(10).take(8).collect::<String>(),
            index + 1,
            timestamp_suffix
        );
        created_work_ids.push(work_id.clone());
        tasks.push(WorkTask {
            work_id: work_id.clone(),
            title: task_title.clone(),
            dod: directive_dod.clone(),
            goal: structured_fields.goal.clone(),
            target_files: structured_fields.target_files.clone(),
            verification_commands: structured_fields.verification_commands.clone(),
            non_goals: structured_fields.non_goals.clone(),
            work_execution_mode: structured_fields.work_execution_mode.clone(),
            assignee: chief.id.clone(),
            status: "pending".to_string(),
            directive_id: Some(directive_id.clone()),
            risk_level: Some(normalized_risk_level.clone()),
            due_by: Some(due_by.clone()),
            execution_mode: None,
        });

        let chief_group_id = resolve_group_root_id(&chief.id, &reports_to_map);
        let _ = append_metrics_event(
            paths,
            json!({
                "eventType": "directive.routed",
                "timestamp": Utc::now().to_rfc3339(),
                "workdir": workdir_key.to_string(),
                "directiveId": directive_id.clone(),
                "workId": work_id.clone(),
                "actorType": "system",
                "actorId": "followup-orchestrator",
                "targetChief": chief.id.clone(),
                "chiefGroupId": chief_group_id,
                "operatingMode": normalized_operating_mode.clone(),
                "riskLevel": normalized_risk_level.clone(),
                "policyHash": policy_hash.clone(),
            }),
            metrics_max_entries,
        )
        .await;

        if runtime_settings.execution.directive_auto_approve {
            append_auto_approval_events(
                paths,
                workdir_key,
                &directive_id,
                &work_id,
                &normalized_operating_mode,
                &normalized_risk_level,
                &policy_hash,
                &chief.id,
                "system-auto-followup",
                metrics_max_entries,
            )
            .await?;
        }
    }

    write_tasks_with_merge(repository, paths, &tasks).await?;
    Ok((directive_id, created_work_ids))
}

async fn archive_stage_record_to_history(
    workdir: &Path,
    task: &WorkTask,
    stage: &str,
    selected_agents: &[RuntimeUserAgent],
    operating_mode: &str,
    policy_hash: &str,
) -> Result<Option<PathBuf>, ApplicationError> {
    archive::archive_stage_record_to_history(
        workdir,
        task,
        stage,
        selected_agents,
        operating_mode,
        policy_hash,
    )
    .await
}

struct ExperienceReflectionSpawnArgs {
    work_id: String,
    task_title: String,
    directive_id: Option<String>,
    assignee: String,
    workdir: PathBuf,
    company_dir: PathBuf,
    paths: RuntimePaths,
    rag_engine_root: Option<PathBuf>,
    push_tx: broadcast::Sender<WsPushEvent>,
    workdir_string: String,
    logs: Arc<RwLock<LogBuffers>>,
    verification_commands: Vec<String>,
    /// Phase 21: 마지막 커밋에서 변경된 파일 목록
    changed_files: Vec<String>,
    /// Phase 3: 실행 모드 (solo/standard/full)
    execution_mode: Option<String>,
}

/// CYCLE_END 이후 백그라운드에서 EpisodeRecord를 저장하고 반성문을 생성한다.
async fn run_experience_and_reflection(args: ExperienceReflectionSpawnArgs) {
    let ExperienceReflectionSpawnArgs {
        work_id,
        task_title,
        directive_id,
        assignee,
        workdir,
        company_dir,
        paths,
        rag_engine_root,
        push_tx,
        workdir_string,
        logs,
        verification_commands,
        changed_files,
        execution_mode,
    } = args;

    // 1. file_accuracy 읽기
    let file_accuracy = experience_store::read_last_file_accuracy(&paths, &work_id).await;

    // Phase R5: plan-confidence.json에서 pre_confidence 읽기
    let (pre_confidence, uncertainty_areas) = {
        let conf_path = workdir
            .join(".agentCompany")
            .join("work")
            .join(&work_id)
            .join("plan-confidence.json");
        if let Ok(raw) = tokio::fs::read_to_string(&conf_path).await {
            if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
                let pre = val
                    .get("confidenceScore")
                    .and_then(|v| v.as_u64())
                    .map(|v| v as u32);
                let areas: Vec<String> = val
                    .get("uncertaintyAreas")
                    .and_then(|v| v.as_array())
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|v| v.as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default();
                (pre, areas)
            } else {
                (None, Vec::new())
            }
        } else {
            (None, Vec::new())
        }
    };
    // Phase R5: post_confidence = file_accuracy 기반 (Success → accuracy*100, 없으면 70)
    let post_confidence = Some(
        file_accuracy
            .map(|acc| (acc * 100.0).round().min(100.0) as u32)
            .unwrap_or(70),
    );

    // 2. EpisodeRecord 구성 및 저장
    let episode = experience_store::EpisodeRecord {
        work_id: work_id.clone(),
        directive_id,
        task_title: task_title.clone(),
        assignee,
        outcome: experience_store::EpisodeOutcome::Success,
        file_accuracy,
        verification_passed: None,
        insights: Vec::new(),
        kb_patches: Vec::new(),
        changed_files,
        execution_mode,
        pre_confidence,
        post_confidence,
        uncertainty_areas,
        created_at: Utc::now().to_rfc3339(),
    };

    if let Err(err) = experience_store::save_episode(&workdir, &episode).await {
        let msg = format!(
            "[experience-store] 저장 실패 (work_id={}): {}",
            work_id, err
        );
        push_stdout(&logs, msg.clone()).await;
        push_log_message(&push_tx, &workdir_string, "stderr", &msg);
    } else {
        // Phase 14: 성공 사이클의 검증 명령어 학습
        if !verification_commands.is_empty() {
            experience_store::save_learned_verifications(&workdir, &verification_commands).await;
        }

        // Phase 44: 성공 에피소드 전문성 태깅 업데이트 (백그라운드)
        {
            let exp_workdir = workdir.clone();
            let exp_episode = episode.clone();
            tokio::spawn(async move {
                experience_store::update_agent_expertise(&exp_workdir, &exp_episode).await;
            });
        }
    }

    // Phase 50: 에피소드 10개마다 성능 보고서 자동 생성 (백그라운드)
    {
        let perf_workdir = workdir.clone();
        tokio::spawn(async move {
            experience_store::maybe_generate_performance_report(&perf_workdir).await;
        });
    }

    // Learning Engine: 에피소드 10개마다 학습 데이터 자동 추출 (백그라운드)
    {
        let ep_count_for_learning = experience_store::count_episodes(&workdir).await;
        if ep_count_for_learning > 0 && ep_count_for_learning % 10 == 0 {
            let le_workdir = workdir.clone();
            let le_logs = logs.clone();
            let le_push_tx = push_tx.clone();
            let le_workdir_string = workdir_string.clone();
            tokio::spawn(async move {
                trigger_learning_data_extraction(
                    &le_workdir,
                    &le_logs,
                    &le_push_tx,
                    &le_workdir_string,
                )
                .await;
            });
        }
    }

    // Layer 4: 에피소드 10개마다 프롬프트 진화 실행 (백그라운드)
    {
        let ep_count_for_evo = experience_store::count_episodes(&workdir).await;
        if ep_count_for_evo > 0 && ep_count_for_evo % 10 == 0 {
            let evo_workdir = workdir_string.clone();
            let evo_push_tx = push_tx.clone();
            tokio::spawn(async move {
                if let Some(learning_root) = discover_learning_engine_root() {
                    if let Some(uv_bin) = resolve_uv_binary_runtime() {
                        let project_arg = learning_root.to_string_lossy().to_string();
                        let output = tokio::process::Command::new(&uv_bin)
                            .args([
                                "run",
                                "--project",
                                &project_arg,
                                "-m",
                                "learning_engine.evo.inference",
                                "evolve",
                                "--workdir",
                                &evo_workdir,
                            ])
                            .stdout(std::process::Stdio::piped())
                            .stderr(std::process::Stdio::piped())
                            .output()
                            .await;

                        if let Ok(out) = output {
                            let stdout = String::from_utf8_lossy(&out.stdout);
                            let msg = if out.status.success() {
                                format!(
                                    "Prompt evolution complete: {}",
                                    stdout.trim().chars().take(200).collect::<String>()
                                )
                            } else {
                                "Prompt evolution skipped (no population or insufficient data)"
                                    .to_string()
                            };
                            push_log_message(&evo_push_tx, &evo_workdir, "system", &msg);
                        }
                    }
                }
            });
        }
    }

    // Layer 5: 에피소드 20개마다 병목 분석 + Self-Directive 생성 (백그라운드)
    {
        let ep_count_for_meta = experience_store::count_episodes(&workdir).await;
        if ep_count_for_meta > 0 && ep_count_for_meta % 20 == 0 {
            let meta_workdir = workdir_string.clone();
            let meta_push_tx = push_tx.clone();
            tokio::spawn(async move {
                if let Some(learning_root) = discover_learning_engine_root() {
                    if let Some(uv_bin) = resolve_uv_binary_runtime() {
                        let project_arg = learning_root.to_string_lossy().to_string();
                        let output = tokio::process::Command::new(&uv_bin)
                            .args([
                                "run",
                                "--project",
                                &project_arg,
                                "-m",
                                "learning_engine.meta.inference",
                                "analyze",
                                "--workdir",
                                &meta_workdir,
                            ])
                            .stdout(std::process::Stdio::piped())
                            .stderr(std::process::Stdio::piped())
                            .output()
                            .await;

                        if let Ok(out) = output {
                            if out.status.success() {
                                let stdout = String::from_utf8_lossy(&out.stdout);
                                if let Ok(val) =
                                    serde_json::from_str::<serde_json::Value>(stdout.trim())
                                {
                                    let bn_count = val["bottleneck_count"].as_u64().unwrap_or(0);
                                    let dir_count = val["directive_count"].as_u64().unwrap_or(0);
                                    if bn_count > 0 {
                                        push_log_message(
                                            &meta_push_tx,
                                            &meta_workdir,
                                            "system",
                                            &format!(
                                                "[Meta-Learning] 병목 {}건 감지, Self-Directive {}건 생성. 대시보드에서 확인/승인하세요.",
                                                bn_count, dir_count
                                            ),
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            });
        }
    }

    // Phase 9: 에피소드 5개마다 consolidated-insights.md 재생성 (백그라운드)
    {
        let ep_count = experience_store::count_episodes(&workdir).await;
        if ep_count > 0 && ep_count % 5 == 0 {
            let c_workdir = workdir.clone();
            let c_push_tx = push_tx.clone();
            let c_workdir_string = workdir_string.clone();
            let c_logs = logs.clone();
            tokio::spawn(async move {
                reflection_engine::consolidate_insights(
                    c_workdir,
                    c_push_tx,
                    c_workdir_string,
                    c_logs,
                )
                .await;
            });
        }
    }

    // 3. 최근 5개 에피소드 로드 (현재 에피소드 제외)
    let mut recent = experience_store::load_recent_episodes(&workdir, 6).await;
    recent.retain(|ep| ep.work_id != work_id);
    recent.truncate(5);

    // 4. 반성문 생성 및 저장
    let reflection_result =
        reflection_engine::run_reflection_pass(reflection_engine::ReflectionArgs {
            work_id: work_id.clone(),
            task_title,
            episode,
            recent_episodes: recent,
            workdir: workdir.clone(),
            company_dir: company_dir.clone(),
            rag_engine_root: rag_engine_root.clone(),
            push_tx: push_tx.clone(),
            workdir_string: workdir_string.clone(),
            logs: logs.clone(),
            failure_kind: None,
            retry_count: 0,
            verification_excerpt: None,
        })
        .await;

    // 5. 에피소드에 insights / kb_patches 기록
    if let Some((kb_patch, insights)) = reflection_result {
        let _ = experience_store::update_episode_insights(
            &workdir,
            &work_id,
            insights.clone(),
            vec![kb_patch.clone()],
        )
        .await;

        // Phase 19: Auto KB Patch — insights를 knowledge-base/history/auto-insights-YYYYMM.md에 자동 패치
        if !insights.is_empty() {
            append_auto_insights_to_kb(
                &company_dir,
                &work_id,
                &insights,
                &push_tx,
                &workdir_string,
                &logs,
            )
            .await;
        }
    }

    // 6. learned-patterns RAG 재인덱싱
    let reindex_msg = format!(
        "[history-reindex] learned-patterns 재인덱싱 큐잉: trigger=reflection:{}",
        work_id
    );
    push_stdout(&logs, reindex_msg.clone()).await;
    push_log_message(&push_tx, &workdir_string, "stdout", &reindex_msg);
    dispatch_history_reindex(HistoryReindexDispatchArgs {
        rag_engine_root,
        workdir,
        company_dir,
        workdir_string,
        push_tx,
        logs,
        trigger: format!("reflection:{work_id}"),
    })
    .await;
}

/// Phase 21: 마지막 커밋에서 변경된 파일 목록을 반환한다 (`git diff HEAD~1 --name-only`).
/// 실패하거나 히스토리가 없으면 빈 목록을 반환한다.
async fn read_last_commit_changed_files(workdir: &std::path::Path) -> Vec<String> {
    let Ok(output) = tokio::process::Command::new("git")
        .args(["diff", "HEAD~1", "--name-only"])
        .current_dir(workdir)
        .output()
        .await
    else {
        return vec![];
    };
    if !output.status.success() {
        return vec![];
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .take(30)
        .collect()
}

/// Phase 19: 반성문 insights를 knowledge-base/history/auto-insights-YYYYMM.md에 누적 기록한다.
async fn append_auto_insights_to_kb(
    company_dir: &std::path::Path,
    work_id: &str,
    insights: &[String],
    push_tx: &broadcast::Sender<WsPushEvent>,
    workdir_string: &str,
    logs: &Arc<RwLock<LogBuffers>>,
) {
    let month = Utc::now().format("%Y-%m").to_string();
    let kb_history_dir = company_dir.join("knowledge-base").join("history");
    let _ = tokio::fs::create_dir_all(&kb_history_dir).await;
    let file_path = kb_history_dir.join(format!("auto-insights-{}.md", month));

    // 기존 파일 읽기 (없으면 헤더 생성)
    let existing = tokio::fs::read_to_string(&file_path)
        .await
        .unwrap_or_else(|_| {
            format!(
                "# Auto-Insights {}\n\nRuntime에서 자동으로 누적된 교훈 목록.\n\n",
                month
            )
        });

    // 새 항목 구성
    let timestamp = Utc::now().format("%Y-%m-%d %H:%M UTC").to_string();
    let mut new_entries = format!("## {} (`{}`)\n\n", timestamp, work_id);
    for insight in insights {
        let trimmed = insight.trim();
        if !trimmed.is_empty() {
            new_entries.push_str(&format!("- {}\n", trimmed));
        }
    }
    new_entries.push('\n');

    let updated = format!("{}{}", existing.trim_end(), &format!("\n\n{}", new_entries));

    if let Err(err) = tokio::fs::write(&file_path, updated).await {
        let msg = format!(
            "[auto-kb-patch] 파일 쓰기 실패 ({}): {}",
            file_path.display(),
            err
        );
        push_stdout(logs, msg.clone()).await;
        push_log_message(push_tx, workdir_string, "stderr", &msg);
    } else {
        let msg = format!(
            "[auto-kb-patch] insights {}건 → knowledge-base/history/auto-insights-{}.md",
            insights.len(),
            month
        );
        push_stdout(logs, msg.clone()).await;
        push_log_message(push_tx, workdir_string, "stdout", &msg);
    }
}

/// Learning Engine: 에피소드/메트릭 데이터를 ML feature parquet로 변환한다.
/// `uv run --project <learning-engine> learning_engine/cli.py extract --workdir <workdir>`
async fn trigger_learning_data_extraction(
    workdir: &std::path::Path,
    logs: &Arc<RwLock<LogBuffers>>,
    push_tx: &broadcast::Sender<WsPushEvent>,
    workdir_string: &str,
) {
    let Some(learning_root) = discover_learning_engine_root() else {
        tracing::debug!(
            "[learning-engine] root not found, skipping feature extraction (set AGENT_COMPANY_LEARNING_ENGINE_ROOT)"
        );
        return;
    };

    let Some(uv_bin) = resolve_uv_binary_runtime() else {
        tracing::debug!("[learning-engine] uv binary not found, skipping");
        return;
    };

    let project_arg = learning_root.to_string_lossy().to_string();
    let cli_path = learning_root
        .join("learning_engine")
        .join("cli.py")
        .to_string_lossy()
        .to_string();
    let workdir_arg = workdir.to_string_lossy().to_string();

    let msg = format!(
        "[learning-engine] feature extraction started: workdir={}",
        workdir_arg
    );
    push_stdout(logs, msg.clone()).await;
    push_log_message(push_tx, workdir_string, "stdout", &msg);

    let result = tokio::process::Command::new(&uv_bin)
        .args([
            "run",
            "--project",
            &project_arg,
            &cli_path,
            "extract",
            "--workdir",
            &workdir_arg,
        ])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .output()
        .await;

    match result {
        Ok(output) => {
            let status = output.status;
            let stdout_str = String::from_utf8_lossy(&output.stdout);
            let stderr_str = String::from_utf8_lossy(&output.stderr);
            if status.success() {
                let msg = format!(
                    "[learning-engine] feature extraction done: workdir={}",
                    workdir_arg
                );
                push_stdout(logs, msg.clone()).await;
                push_log_message(push_tx, workdir_string, "stdout", &msg);
            } else {
                let msg = format!(
                    "[learning-engine] extraction failed ({}): stdout={}, stderr={}",
                    format_exit_status_detail(&status),
                    stdout_str.trim(),
                    stderr_str.trim()
                );
                push_stdout(logs, msg.clone()).await;
                push_log_message(push_tx, workdir_string, "stderr", &msg);
            }
        }
        Err(err) => {
            let msg = format!("[learning-engine] extraction spawn error: {err}");
            push_stdout(logs, msg.clone()).await;
            push_log_message(push_tx, workdir_string, "stderr", &msg);
        }
    }
}

/// Learning Engine RL: 오케스트레이션 추천을 가져온다.
/// 모델이 없으면 heuristic_fallback을 반환한다.
/// 실패 시 None (기존 라우팅 유지).
pub(crate) async fn query_rl_orchestrator(
    workdir: &std::path::Path,
    state_json: &str,
) -> Option<serde_json::Value> {
    let Some(learning_root) = discover_learning_engine_root() else {
        return None;
    };

    let Some(uv_bin) = resolve_uv_binary_runtime() else {
        return None;
    };

    let model_dir = workdir
        .join(".agentCompany")
        .join("learning-data")
        .join("models")
        .join("orchestrator");

    // 모델이 없으면 건너뛰기
    let has_model = model_dir.join("ppo_orchestrator.zip").exists()
        || model_dir.join("orchestrator_policy.onnx").exists();
    if !has_model {
        return None;
    }

    let project_arg = learning_root.to_string_lossy().to_string();
    let model_dir_arg = model_dir.to_string_lossy().to_string();

    let result = tokio::process::Command::new(&uv_bin)
        .args([
            "run",
            "--project",
            &project_arg,
            "-m",
            "learning_engine.rl.inference",
            "--model-dir",
            &model_dir_arg,
            "--state-json",
            state_json,
        ])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .output()
        .await;

    match result {
        Ok(output) if output.status.success() => {
            let stdout = String::from_utf8_lossy(&output.stdout);
            serde_json::from_str(stdout.trim()).ok()
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::project_analyzer::{CargoPackage, NodePackage, ProjectContext, RustContext};
    use super::{
        DirectiveRecord, DirectiveStructuredFields, build_readjustment_task,
        build_simple_mode_structured_fields, build_task_title_from_instruction,
        extract_related_work_id_from_instruction,
        find_next_runnable_task_index_for_follow_up_chain, find_repeated_follow_up_directive_id,
        has_follow_up_directive_record, infer_failed_stage_from_blocked_reason,
        infer_resume_status_from_pause_message, is_auto_managed_lead,
        is_readjust_depth_within_limit, is_runtime_stop_cancellation_reason,
        is_task_pause_cancellation_reason, merge_instruction_with_structured_fields,
        normalize_resume_target_status, parse_directive_structured_fields, retry_status_from_stage,
        validate_code_change_only_directive, work_readjust_depth,
    };
    use crate::{
        application::{errors::ApplicationError, ports::outbound::RuntimeUserAgent},
        domain::runtime::entities::WorkTask,
    };

    fn sample_task(title: &str, dod: &[&str]) -> WorkTask {
        WorkTask {
            work_id: "work-123".to_string(),
            title: title.to_string(),
            dod: dod.iter().map(|item| item.to_string()).collect(),
            goal: None,
            target_files: Vec::new(),
            verification_commands: Vec::new(),
            non_goals: Vec::new(),
            work_execution_mode: None,
            assignee: "strategy-chief".to_string(),
            status: "pending".to_string(),
            directive_id: Some("directive-123".to_string()),
            risk_level: Some("high".to_string()),
            due_by: Some("2026-02-24T00:00:00Z".to_string()),
            execution_mode: None,
        }
    }

    fn sample_directive(instruction: &str) -> DirectiveRecord {
        DirectiveRecord {
            directive_id: "directive-123".to_string(),
            workdir: "/tmp/workdir".to_string(),
            issued_by: "ceo-user".to_string(),
            instruction: instruction.to_string(),
            structured_fields: None,
            priority: "high".to_string(),
            operating_mode: "adaptive".to_string(),
            risk_level: "high".to_string(),
            status: "routed".to_string(),
            target_chiefs: vec!["strategy-chief".to_string()],
            due_by: "2026-02-25T00:00:00Z".to_string(),
            created_at: "2026-02-24T00:00:00Z".to_string(),
            updated_at: "2026-02-24T00:00:00Z".to_string(),
        }
    }

    fn sample_runtime_agent(
        org_level: &str,
        display_name: &str,
        persona_summary: &str,
    ) -> RuntimeUserAgent {
        RuntimeUserAgent {
            id: format!("agent-{}", org_level),
            r#type: "codex".to_string(),
            display_name: display_name.to_string(),
            persona_summary: persona_summary.to_string(),
            org_level: org_level.to_string(),
            role_name: if org_level == "lead" || org_level == "worker" {
                "delivery-lead".to_string()
            } else {
                "implementation-engineer".to_string()
            },
            primary_goal: "test".to_string(),
            reports_to: None,
            created_at: "2026-02-25T00:00:00Z".to_string(),
            tone: None,
            strengths: vec![],
            limitations: vec![],
            primary_kpis: vec![],
            model_override: None,
            domain: None,
        }
    }

    #[test]
    fn follow_up_directive_record_detection_supports_marker_and_keyword_signals() {
        let marker_hit = vec![sample_directive(
            "[FOLLOW-UP:work-123] COMPOUND 후속 작업 착수",
        )];
        assert!(has_follow_up_directive_record(&marker_hit, "work-123"));

        let keyword_hit = vec![sample_directive(
            "work-123 runtime_control.rs 분할 백로그를 후속 directive로 등록",
        )];
        assert!(has_follow_up_directive_record(&keyword_hit, "work-123"));

        let miss = vec![
            sample_directive("work-123 관련 일반 공지"),
            sample_directive("runtime_control.rs 백로그 정리"),
        ];
        assert!(!has_follow_up_directive_record(&miss, "work-123"));
    }

    #[test]
    fn follow_up_directive_record_detection_rejects_partial_keyword_signals() {
        let partial = vec![
            sample_directive("work-123 runtime control.rs split 승인 안내"),
            sample_directive("work-123 runtime control.rs backlog 정리"),
        ];
        assert!(!has_follow_up_directive_record(&partial, "work-123"));
    }

    #[test]
    fn follow_up_directive_record_detection_accepts_marker_case_and_rejects_other_work_id() {
        let case_variant_marker = vec![sample_directive(
            "[follow-up:WORK-123] COMPOUND 후속 작업 착수",
        )];
        assert!(has_follow_up_directive_record(
            &case_variant_marker,
            "work-123"
        ));
        assert!(!has_follow_up_directive_record(
            &case_variant_marker,
            "work-999"
        ));
    }

    #[test]
    fn follow_up_directive_record_detection_requires_work_id_for_keyword_path() {
        let without_work_id = vec![sample_directive(
            "runtime_control.rs split backlog 후속 directive 등록",
        )];
        assert!(!has_follow_up_directive_record(
            &without_work_id,
            "work-123"
        ));
    }

    #[test]
    fn follow_up_directive_record_detection_ignores_inactive_status() {
        let inactive = vec![DirectiveRecord {
            status: "closed".to_string(),
            ..sample_directive("[FOLLOW-UP:work-123] COMPOUND 후속 작업 착수")
        }];
        assert!(!has_follow_up_directive_record(&inactive, "work-123"));

        let submitted = vec![DirectiveRecord {
            status: "submitted".to_string(),
            ..sample_directive("[FOLLOW-UP:work-123] COMPOUND 후속 작업 착수")
        }];
        assert!(has_follow_up_directive_record(&submitted, "work-123"));
    }

    #[test]
    fn follow_up_chain_next_runnable_prefers_tail_then_wraps() {
        let mut current = sample_task("cycle-end waiting", &[]);
        current.work_id = "work-0".to_string();
        current.status = "done".to_string();

        let mut queued = sample_task("queued follow-up", &[]);
        queued.work_id = "work-1".to_string();
        queued.status = "pending".to_string();

        let mut wrapped = sample_task("wrapped runnable", &[]);
        wrapped.work_id = "work-2".to_string();
        wrapped.status = "pending".to_string();

        let tasks = vec![current.clone(), queued, wrapped.clone()];
        assert_eq!(
            find_next_runnable_task_index_for_follow_up_chain(&tasks, 0),
            Some(1)
        );

        let tasks = vec![wrapped, current];
        assert_eq!(
            find_next_runnable_task_index_for_follow_up_chain(&tasks, 1),
            Some(0)
        );
    }

    #[test]
    fn follow_up_chain_next_runnable_returns_none_without_pending_tasks() {
        let mut done_1 = sample_task("done-1", &[]);
        done_1.work_id = "work-a".to_string();
        done_1.status = "done".to_string();

        let mut done_2 = sample_task("done-2", &[]);
        done_2.work_id = "work-b".to_string();
        done_2.status = "done".to_string();

        let tasks = vec![done_1, done_2];
        assert_eq!(
            find_next_runnable_task_index_for_follow_up_chain(&tasks, 0),
            None
        );
    }

    #[test]
    fn repeated_follow_up_detection_requires_title_and_body_similarity() {
        let directives = vec![sample_directive(
            "후속 작업 진행 요청: 결제 흐름 안정화\nrelatedWorkId: work-123\ngoal: 결제 API 타임아웃 수정\ntargetFiles: mcp-server/src/payment/mod.rs\nverificationCommands: cargo test --quiet -p mcp-server\nnonGoals: 문서만 수정하지 않는다.",
        )];

        let similar_candidate = "후속 작업 진행 요청: 결제 흐름 안정화 (related: work-123)\ngoal: 결제 API 타임아웃 수정 및 회귀 테스트\ntargetFiles: mcp-server/src/payment/mod.rs\nverificationCommands: cargo test --quiet -p mcp-server\nnonGoals: 문서만 반복 수정하지 않는다.";
        let similar_title = build_task_title_from_instruction(similar_candidate);
        assert_eq!(
            find_repeated_follow_up_directive_id(&directives, similar_candidate, &similar_title),
            Some("directive-123".to_string())
        );

        let different_body_candidate = "후속 작업 진행 요청: 결제 흐름 안정화 (related: work-123)\ngoal: 대시보드 레이아웃 개선\ntargetFiles: web/src/app/routes/dashboard.tsx\nverificationCommands: npm -C web run -s typecheck\nnonGoals: 결제 API 변경은 제외한다.";
        let different_title = build_task_title_from_instruction(different_body_candidate);
        assert_eq!(
            find_repeated_follow_up_directive_id(
                &directives,
                different_body_candidate,
                &different_title,
            ),
            None
        );
    }

    #[test]
    fn build_task_title_from_instruction_formats_follow_up_title_for_users() {
        let instruction = "후속 작업 진행 요청: 결제 이탈 개선\n- relatedWorkId: work-123\n- internalMarker: [FOLLOW-UP:work-123]";
        let title = build_task_title_from_instruction(instruction);
        assert_eq!(
            title,
            "후속 작업 진행 요청: 결제 이탈 개선 (related: work-123)"
        );
    }

    #[test]
    fn build_task_title_from_instruction_handles_legacy_marker_prefix() {
        let instruction = "[FOLLOW-UP:work-123] COMPOUND 후속 작업 착수\n- originWorkId: work-123";
        let title = build_task_title_from_instruction(instruction);
        assert_eq!(title, "후속 작업 진행 (related: work-123)");
    }

    #[test]
    fn infer_failed_stage_from_blocked_reason_extracts_execution_stage() {
        assert_eq!(
            infer_failed_stage_from_blocked_reason("COMPOUND 자동 실행 실패: merge error"),
            Some("COMPOUND")
        );
        assert_eq!(
            infer_failed_stage_from_blocked_reason("WORK 자동 실행 실패: timeout"),
            Some("WORK")
        );
        assert_eq!(
            infer_failed_stage_from_blocked_reason("승인 대기: PLAN -> WORK"),
            None
        );
    }

    #[test]
    fn retry_status_from_stage_maps_runtime_status() {
        assert_eq!(retry_status_from_stage("PLAN"), "planning");
        assert_eq!(retry_status_from_stage("WORK"), "working");
        assert_eq!(retry_status_from_stage("REVIEW"), "reviewing");
        assert_eq!(retry_status_from_stage("COMPOUND"), "compounding");
    }

    #[test]
    fn build_task_title_from_instruction_strips_inline_follow_up_metadata_suffix() {
        let instruction = "[FOLLOW-UP:work-123] COMPOUND 후속 작업 착수 - originWorkId: work-123 - originTitle: 결제 이탈 개선";
        let title = build_task_title_from_instruction(instruction);
        assert_eq!(title, "후속 작업 진행 (related: work-123)");
    }

    #[test]
    fn code_change_only_directive_validation_allows_source_change_instruction() {
        let result = validate_code_change_only_directive(
            "mcp-server/src/application/usecases/runtime_control.rs의 승인 정책을 수정하고 단위 테스트를 추가해 주세요.",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_allows_follow_up_with_scope_line() {
        let instruction = "후속 작업 진행 요청: autosave 안정화\n- relatedWorkId: work-123\nscope: src/ 하위 관련 파일(예: apps/web/src/**, apps/api/src/**, web/src/**, mcp-server/src/**)을 수정/구현하고 테스트를 추가한다.\ngoal: autosave 안정화 후 검증까지 통과한다.\ntargetFiles: apps/web/src/**, apps/api/src/**, web/src/**, mcp-server/src/**\nverificationCommands: cargo test --quiet -p mcp-server, npm -C web run -s typecheck\nnonGoals: 정책 문구/문서만 반복 수정하지 않는다. 최소 1개 이상의 소스 코드 수정과 테스트를 포함한다.";
        let result = validate_code_change_only_directive(instruction);
        assert!(result.is_ok());
    }

    #[test]
    fn simple_mode_structured_fields_auto_populate_scope_and_verification() {
        let raw_instruction = "대시보드 승인 대기 UX를 개선하고 runtime API 응답 오류를 수정해줘";
        let parsed = parse_directive_structured_fields(
            raw_instruction,
            "승인 대기 UX 개선 및 API 오류 수정",
        );
        let (draft, notices) =
            build_simple_mode_structured_fields(parsed, raw_instruction, "low", &[], None);

        assert!(!draft.target_files.is_empty());
        assert!(!draft.verification_commands.is_empty());
        assert!(!draft.non_goals.is_empty());
        assert!(!notices.is_empty());

        let merged = merge_instruction_with_structured_fields(raw_instruction, &draft);
        assert!(merged.contains("targetFiles:"));
        assert!(merged.contains("verificationCommands:"));
        assert!(merged.contains("nonGoals:"));
    }

    #[test]
    fn simple_mode_high_risk_adds_db_scope_guard() {
        let fields = DirectiveStructuredFields {
            goal: None,
            target_files: vec![],
            verification_commands: vec![],
            non_goals: vec![],
            work_execution_mode: None,
        };
        let (draft, _) =
            build_simple_mode_structured_fields(fields, "결제 장애 수정", "high", &[], None);
        assert!(
            draft
                .non_goals
                .iter()
                .any(|item| item.contains("운영 리스크가 큰 변경"))
        );
    }

    #[test]
    fn simple_mode_structured_fields_prefers_frontend_scope_for_product_requests() {
        let fields = DirectiveStructuredFields {
            goal: None,
            target_files: vec![],
            verification_commands: vec![],
            non_goals: vec![],
            work_execution_mode: None,
        };
        let project_context = ProjectContext {
            node: vec![NodePackage {
                path: "web".to_string(),
                name: "web".to_string(),
                scripts: [("typecheck".to_string(), "tsc --noEmit".to_string())]
                    .into_iter()
                    .collect(),
                framework: Some("React+Vite".to_string()),
            }],
            rust: Some(RustContext {
                is_workspace: true,
                members: vec![CargoPackage {
                    name: "mcp-server".to_string(),
                    path: "mcp-server".to_string(),
                    has_tests: true,
                }],
            }),
            ..ProjectContext::default()
        };
        let file_candidates = vec![
            "web/src/app/routes/dashboard.tsx".to_string(),
            "web/src/features/runtime-control/model/runtime-types.ts".to_string(),
            "mcp-server/src/application/usecases/runtime_control.rs".to_string(),
        ];

        let (draft, _) = build_simple_mode_structured_fields(
            fields,
            "Wix처럼 사용자가 드래그앤드롭으로 홈페이지를 쉽게 만들 수 있게 구성해줘",
            "low",
            &file_candidates,
            Some(&project_context),
        );

        assert!(draft.target_files.iter().any(|item| item == "web/src/**"));
        assert!(
            draft
                .verification_commands
                .iter()
                .any(|item| item == "npm -C web run typecheck")
        );
    }

    #[test]
    fn prepare_directive_instruction_from_fields_auto_enriches_direct_submit_requests() {
        let parsed_fields = DirectiveStructuredFields {
            goal: None,
            target_files: vec![],
            verification_commands: vec![],
            non_goals: vec![],
            work_execution_mode: None,
        };
        let project_context = ProjectContext {
            node: vec![NodePackage {
                path: "web".to_string(),
                name: "web".to_string(),
                scripts: [("typecheck".to_string(), "tsc --noEmit".to_string())]
                    .into_iter()
                    .collect(),
                framework: Some("React+Vite".to_string()),
            }],
            ..ProjectContext::default()
        };
        let file_candidates = vec![
            "web/src/app/composition/dashboard/directive/use-dashboard-directive-actions.ts"
                .to_string(),
            "web/src/app/composition/dashboard/directive/dashboard-directive-hero.tsx".to_string(),
        ];

        let prepared = super::prepare_directive_instruction_from_fields(
            "Wix처럼 사용자가 드래그앤드롭으로 홈페이지를 쉽게 만들 수 있게 구성해줘",
            "low",
            parsed_fields,
            &file_candidates,
            Some(&project_context),
            false,
        )
        .expect("direct submit requests should be enriched");

        assert!(prepared.normalized_instruction.contains("targetFiles:"));
        assert!(
            prepared
                .normalized_instruction
                .contains("verificationCommands:")
        );
        assert!(prepared.normalized_instruction.contains("nonGoals:"));
        assert_eq!(
            prepared.structured_fields.target_files,
            vec!["web/src/**".to_string()]
        );
        assert!(
            prepared
                .structured_fields
                .verification_commands
                .iter()
                .any(|item| item == "npm -C web run typecheck")
        );
    }

    #[test]
    fn prepare_directive_instruction_from_fields_auto_enriches_generic_usability_requests() {
        let parsed_fields = DirectiveStructuredFields {
            goal: None,
            target_files: vec![],
            verification_commands: vec![],
            non_goals: vec![],
            work_execution_mode: None,
        };
        let project_context = ProjectContext {
            node: vec![NodePackage {
                path: "web".to_string(),
                name: "web".to_string(),
                scripts: [("typecheck".to_string(), "tsc --noEmit".to_string())]
                    .into_iter()
                    .collect(),
                framework: Some("React+Vite".to_string()),
            }],
            rust: Some(RustContext {
                is_workspace: true,
                members: vec![CargoPackage {
                    name: "mcp-server".to_string(),
                    path: "mcp-server".to_string(),
                    has_tests: true,
                }],
            }),
            ..ProjectContext::default()
        };
        let file_candidates = vec![
            "web/src/app/composition/dashboard/directive/dashboard-directive-hero.tsx".to_string(),
            "mcp-server/src/application/usecases/runtime_control.rs".to_string(),
        ];

        let prepared = super::prepare_directive_instruction_from_fields(
            "사용자가 복잡한 설정 없이 그냥 사용할 수 있도록 개선해줘",
            "low",
            parsed_fields,
            &file_candidates,
            Some(&project_context),
            false,
        )
        .expect("generic usability requests should be enriched");

        assert!(prepared.normalized_instruction.contains("goal:"));
        assert!(prepared.normalized_instruction.contains("nonGoals:"));
        assert!(!prepared.structured_fields.target_files.is_empty());
        assert!(!prepared.structured_fields.verification_commands.is_empty());
    }

    #[test]
    fn prepare_directive_instruction_from_fields_allows_analysis_only_requests() {
        let parsed_fields = DirectiveStructuredFields {
            goal: None,
            target_files: vec![],
            verification_commands: vec![],
            non_goals: vec![],
            work_execution_mode: None,
        };
        let project_context = ProjectContext {
            rust: Some(RustContext {
                is_workspace: true,
                members: vec![CargoPackage {
                    name: "mcp-server".to_string(),
                    path: "mcp-server".to_string(),
                    has_tests: true,
                }],
            }),
            ..ProjectContext::default()
        };
        let file_candidates =
            vec!["mcp-server/src/application/usecases/runtime_control.rs".to_string()];

        let prepared = super::prepare_directive_instruction_from_fields(
            "백엔드 API 버그 원인을 분석해 주세요.",
            "low",
            parsed_fields,
            &file_candidates,
            Some(&project_context),
            false,
        )
        .expect("analysis-only requests should be accepted");

        assert!(prepared.normalized_instruction.contains("goal:"));
        assert!(prepared.normalized_instruction.contains("nonGoals:"));
    }

    #[test]
    fn parse_directive_structured_fields_extracts_work_execution_mode() {
        let parsed = parse_directive_structured_fields(
            "goal: 결제 안정화\ntargetFiles: mcp-server/src/**\nverificationCommands: cargo test --quiet -p mcp-server\nnonGoals: 문서만 수정 금지\nworkExecutionMode: multi",
            "결제 안정화",
        );
        assert_eq!(parsed.work_execution_mode.as_deref(), Some("multi"));
    }

    #[test]
    fn parse_directive_structured_fields_extracts_force_single_flag() {
        let parsed = parse_directive_structured_fields(
            "goal: 대시보드 개선\ntargetFiles: web/src/**\nverificationCommands: npm -C web run -s typecheck\nnonGoals: 문서만 수정 금지\nforceSingle: true",
            "대시보드 개선",
        );
        assert_eq!(parsed.work_execution_mode.as_deref(), Some("single"));
    }

    #[test]
    fn parse_directive_structured_fields_preserves_regex_pipe_in_verification_command() {
        let parsed = parse_directive_structured_fields(
            "goal: 벤치 명령 정합성 점검\ntargetFiles: README.md\nverificationCommands: rg -n \"run-task|benchmark|minRuns\" README.md scripts .github/workflows mcp-server/src\nnonGoals: docs-only 금지",
            "벤치 명령 정합성 점검",
        );
        assert_eq!(parsed.verification_commands.len(), 1);
        assert!(
            parsed.verification_commands[0].contains("run-task|benchmark|minRuns"),
            "verification command should keep regex alternation: {:?}",
            parsed.verification_commands
        );
    }

    #[test]
    fn parse_directive_structured_fields_supports_pipe_separator_with_whitespace() {
        let parsed = parse_directive_structured_fields(
            "goal: 스코프 분할\ntargetFiles: mcp-server/src/** | web/src/**\nverificationCommands: cargo test -q -p mcp-server\nnonGoals: docs-only 금지",
            "스코프 분할",
        );
        assert_eq!(
            parsed.target_files,
            vec!["mcp-server/src/**".to_string(), "web/src/**".to_string()]
        );
    }

    #[test]
    fn validate_required_structured_fields_rejects_missing_non_goals() {
        let fields = DirectiveStructuredFields {
            goal: Some("테스트 목표".to_string()),
            target_files: vec!["mcp-server/src/**".to_string()],
            verification_commands: vec!["cargo test --quiet -p mcp-server".to_string()],
            non_goals: vec![],
            work_execution_mode: None,
        };
        let result = super::validate_required_structured_fields(&fields);
        assert!(result.is_err());
    }

    #[test]
    fn code_change_only_directive_validation_rejects_artifact_only_instruction() {
        let result = validate_code_change_only_directive(
            "운영 보고서와 회의록만 정리하고 chief brief 문서만 갱신해 주세요.",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
                assert!(message.contains("instruction에 코드 변경 범위"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_rejects_artifact_focused_test_plan() {
        let result = validate_code_change_only_directive(
            "테스트 계획 문서를 추가하고 리뷰 보고서를 정리해 주세요.",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_rejects_scope_hint_without_change_action_when_artifact_focused()
     {
        let result = validate_code_change_only_directive(
            "web/src/app/routes/dashboard.tsx 관련 문서만 정리해 주세요.",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_rejects_context_and_action_when_artifact_focused_without_explicit_scope()
     {
        let result = validate_code_change_only_directive("코드를 변경하고 회의록을 정리해 주세요.");
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_rejects_explicit_scope_without_action_when_artifact_terms_exist()
     {
        let result = validate_code_change_only_directive(
            "mcp-server/src/application/usecases/runtime_control.rs 관련 chief-brief 요약 문서를 작성해 주세요.",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_rejects_artifact_terms_with_ambiguous_module_scope() {
        let result = validate_code_change_only_directive(
            "모듈 문서를 수정하고 리뷰 보고서를 정리해 주세요.",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_rejects_artifact_update_with_keyword_only_scope() {
        let result = validate_code_change_only_directive(
            "코드 변경 보고서를 수정하고 chief brief를 업데이트해 주세요.",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_rejects_scope_only_instruction_without_change_action()
    {
        let result = validate_code_change_only_directive(
            "mcp-server/src/application/usecases/runtime_control.rs 파일 상태를 확인해 주세요.",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_rejects_explicit_scope_with_no_change_phrase() {
        let result = validate_code_change_only_directive(
            "mcp-server/src/application/usecases/runtime_control.rs 파일은 수정하지 않고 review-report.md만 정리해 주세요.",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_rejects_compact_no_code_change_phrase() {
        let result = validate_code_change_only_directive(
            "후속작업진행요청:이번사이클부터코드변경형작업만허용한다.코드변경없이review-report.md만작성해주세요.",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_rejects_do_not_modify_phrase() {
        let result = validate_code_change_only_directive(
            "Do not modify mcp-server/src/application/usecases/runtime_control.rs and only update output.md.",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_rejects_code_context_without_change_action() {
        let result = validate_code_change_only_directive("백엔드 API 버그 원인을 분석해 주세요.");
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_rejects_artifact_docs_with_backend_api_context() {
        let result = validate_code_change_only_directive(
            "백엔드 API 문서를 업데이트하고 dashboard 보고서를 정리해 주세요.",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_rejects_policy_only_instruction_without_concrete_scope()
     {
        let result = validate_code_change_only_directive(
            "이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-728cc847-1-20260225-180207879)",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_rejects_follow_up_request_without_code_scope() {
        let result = validate_code_change_only_directive(
            "후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-728cc847-1-20260225-180207879)",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_rejects_follow_up_request_without_code_scope_for_latest_origin()
     {
        let result = validate_code_change_only_directive(
            "후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-47059e85-1-20260225-183154048)",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_rejects_follow_up_request_without_code_scope_for_current_origin()
     {
        let result = validate_code_change_only_directive(
            "후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-b2552a91-1-20260225-190438202)",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_rejects_follow_up_request_without_code_scope_for_follow_up_origin()
     {
        let result = validate_code_change_only_directive(
            "후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-80da1633-1-20260225-193552048)",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_rejects_follow_up_request_without_code_scope_for_compound_origin()
     {
        let result = validate_code_change_only_directive(
            "후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-754ae970-1-20260225-200415689)",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_rejects_policy_with_artifact_scope_without_change_action()
     {
        let result = validate_code_change_only_directive(
            "이번 사이클부터 코드 변경형 작업만 허용한다. mcp-server/src/application/usecases/runtime_control.rs 관련 문서를 정리해 주세요.",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_rejects_hyphenated_policy_with_artifact_scope_without_change_action()
     {
        let result = validate_code_change_only_directive(
            "후속 작업 진행 요청: 이번 사이클부터 코드-변경형 작업만 허용한다. mcp-server/src/application/usecases/runtime_control.rs 관련 문서를 정리해 주세요.",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_rejects_compact_policy_only_instruction_without_concrete_scope()
     {
        let result = validate_code_change_only_directive(
            "후속작업진행요청:이번사이클부터코드변경형작업만허용한다.(related:work-47059e85-1-20260225-183154048)",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_rejects_compact_policy_with_artifact_scope_without_change_action()
     {
        let result = validate_code_change_only_directive(
            "후속작업진행요청:이번사이클부터코드변경형작업만허용한다.mcp-server/src/application/usecases/runtime_control.rs관련문서를정리해주세요.",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_allows_code_scope_with_artifact_reporting() {
        let result = validate_code_change_only_directive(
            "mcp-server/src/application/usecases/runtime_control.rs 코드를 수정하고 검증 보고서를 outputDir에 정리해 주세요.",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_allows_policy_instruction_with_concrete_scope() {
        let result = validate_code_change_only_directive(
            "이번 사이클부터 코드 변경형 작업만 허용한다. mcp-server/src/application/usecases/runtime_control.rs 파일을 수정하고 테스트를 추가해 주세요.",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_allows_policy_instruction_with_concrete_scope_and_artifact_reporting()
     {
        let result = validate_code_change_only_directive(
            "이번 사이클부터 코드 변경형 작업만 허용한다. mcp-server/src/application/usecases/runtime_control.rs 파일을 수정하고 검증 보고서를 정리해 주세요.",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_allows_hyphenated_policy_with_concrete_scope() {
        let result = validate_code_change_only_directive(
            "후속 작업 진행 요청: 이번 사이클부터 코드-변경형 작업만 허용한다. mcp-server/src/application/usecases/runtime_control.rs 파일을 수정하고 테스트를 추가해 주세요.",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_allows_compact_policy_with_concrete_scope() {
        let result = validate_code_change_only_directive(
            "후속작업진행요청:이번사이클부터코드변경형작업만허용한다.mcp-server/src/application/usecases/runtime_control.rs파일을수정하고테스트를추가해주세요.",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_allows_latest_follow_up_with_concrete_scope() {
        let result = validate_code_change_only_directive(
            "후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. mcp-server/src/application/usecases/runtime_control.rs 파일을 수정하고 테스트를 추가해 주세요. (related: work-47059e85-1-20260225-183154048)",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_allows_current_follow_up_with_concrete_scope() {
        let result = validate_code_change_only_directive(
            "후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. mcp-server/src/application/usecases/runtime_control.rs 파일을 수정하고 테스트를 추가해 주세요. (related: work-b2552a91-1-20260225-190438202)",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_allows_follow_up_origin_with_concrete_scope() {
        let result = validate_code_change_only_directive(
            "후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. mcp-server/src/application/usecases/runtime_control.rs 파일을 수정하고 테스트를 추가해 주세요. (related: work-80da1633-1-20260225-193552048)",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_allows_compound_origin_with_concrete_scope() {
        let result = validate_code_change_only_directive(
            "후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. mcp-server/src/application/usecases/runtime_control.rs 파일을 수정하고 테스트를 추가해 주세요. (related: work-754ae970-1-20260225-200415689)",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_rejects_current_origin_title_field_without_code_scope()
    {
        let result = validate_code_change_only_directive(
            "title=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-b2552a91-1-20260225-190438202)",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_allows_current_origin_title_field_with_concrete_scope()
    {
        let result = validate_code_change_only_directive(
            "title=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-b2552a91-1-20260225-190438202)\nscope=mcp-server/src/application/usecases/runtime_control.rs 파일을 수정하고 테스트를 추가해 주세요.",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_allows_title_with_scope_colon_mixed_delimiters() {
        let result = validate_code_change_only_directive(
            "title=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-b2552a91-1-20260225-190438202)\nscope: mcp-server/src/application/usecases/runtime_control.rs 파일을 수정하고 테스트를 추가해 주세요.",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_allows_title_with_bulleted_scope_equals() {
        let result = validate_code_change_only_directive(
            "title=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-b2552a91-1-20260225-190438202)\n- scope = web/src/app/routes/dashboard.tsx 파일을 수정하고 테스트를 추가해 주세요.",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_allows_title_with_checkbox_scope_equals() {
        let result = validate_code_change_only_directive(
            "title=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-b2552a91-1-20260225-190438202)\n- [ ] scope = web/src/app/routes/dashboard.tsx 파일을 수정하고 테스트를 추가해 주세요.",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_allows_title_with_checked_scope_colon() {
        let result = validate_code_change_only_directive(
            "title=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-b2552a91-1-20260225-190438202)\n* [x] scope: mcp-server/src/application/usecases/runtime_control.rs 파일을 수정하고 테스트를 추가해 주세요.",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_allows_title_with_plus_checkbox_scope_equals() {
        let result = validate_code_change_only_directive(
            "title=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-b2552a91-1-20260225-190438202)\n+ [ ] scope = web/src/app/routes/dashboard.tsx 파일을 수정하고 테스트를 추가해 주세요.",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_allows_title_with_numbered_scope_equals() {
        let result = validate_code_change_only_directive(
            "title=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-b2552a91-1-20260225-190438202)\n1. scope = web/src/app/routes/dashboard.tsx 파일을 수정하고 테스트를 추가해 주세요.",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_allows_title_with_parenthesized_number_scope_colon() {
        let result = validate_code_change_only_directive(
            "title=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-b2552a91-1-20260225-190438202)\n- (1) [x] scope: mcp-server/src/application/usecases/runtime_control.rs 파일을 수정하고 테스트를 추가해 주세요.",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_rejects_follow_up_origin_title_field_without_code_scope()
     {
        let result = validate_code_change_only_directive(
            "title=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-80da1633-1-20260225-193552048)",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_allows_follow_up_origin_title_field_with_concrete_scope()
     {
        let result = validate_code_change_only_directive(
            "title=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-80da1633-1-20260225-193552048)\nscope=mcp-server/src/application/usecases/runtime_control.rs 파일을 수정하고 테스트를 추가해 주세요.",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_rejects_current_origin_title_with_dod_without_concrete_scope()
     {
        let result = validate_code_change_only_directive(
            "title=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-80da1633-1-20260225-193552048)\nDoD:\n- Chief brief가 작성/확정되었다.\n- Lead/Member 실행 결과가 리뷰 완료되었다.\n- CEO 대시보드에 완료 상태가 반영되었다.",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
                assert!(message.contains("instruction에 코드 변경 범위"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_allows_current_origin_title_with_scope_and_dod() {
        let result = validate_code_change_only_directive(
            "title=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-80da1633-1-20260225-193552048)\nscope=mcp-server/src/application/usecases/runtime_control.rs 파일을 수정하고 테스트를 추가해 주세요.\nDoD:\n- Chief brief가 작성/확정되었다.\n- Lead/Member 실행 결과가 리뷰 완료되었다.\n- CEO 대시보드에 완료 상태가 반영되었다.",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_rejects_compound_origin_title_with_dod_without_concrete_scope()
     {
        let result = validate_code_change_only_directive(
            "title=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-754ae970-1-20260225-200415689)\nDoD:\n- Chief brief가 작성/확정되었다.\n- Lead/Member 실행 결과가 리뷰 완료되었다.\n- CEO 대시보드에 완료 상태가 반영되었다.",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
                assert!(message.contains("instruction에 코드 변경 범위"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_allows_compound_origin_title_with_scope_and_dod() {
        let result = validate_code_change_only_directive(
            "title=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-754ae970-1-20260225-200415689)\nscope=mcp-server/src/application/usecases/runtime_control.rs 파일을 수정하고 테스트를 추가해 주세요.\nDoD:\n- Chief brief가 작성/확정되었다.\n- Lead/Member 실행 결과가 리뷰 완료되었다.\n- CEO 대시보드에 완료 상태가 반영되었다.",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_rejects_plan_command_title_with_dod_without_concrete_scope()
     {
        let result = validate_code_change_only_directive(
            "Virtual AI Agent Company 자동 실행 지시.\nstage=PLAN\nworkId=work-b0f37397-1-20260225-205632160\nrole=strategy-chief\nagent=Strategy Chief\noperatingMode=governed\npolicyHash=789d9bec93b39b77\ntitle=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-fb0e8d1a-1-20260225-202938898)\noutputDir=/Users/foodtech/agentCompany/.agentCompany/work/work-b0f37397-1-20260225-205632160/plan/edb25086-ac9a-4638-8ab8-6108098c3998\nDoD:\n- Chief brief가 작성/확정되었다.\n- Lead/Member 실행 결과가 리뷰 완료되었다.\n- CEO 대시보드에 완료 상태가 반영되었다.",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
                assert!(message.contains("instruction에 코드 변경 범위"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_allows_plan_command_title_with_dod_and_concrete_scope()
    {
        let result = validate_code_change_only_directive(
            "Virtual AI Agent Company 자동 실행 지시.\nstage=PLAN\nworkId=work-b0f37397-1-20260225-205632160\nrole=strategy-chief\nagent=Strategy Chief\noperatingMode=governed\npolicyHash=789d9bec93b39b77\ntitle=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-fb0e8d1a-1-20260225-202938898)\nscope=mcp-server/src/application/usecases/runtime_control.rs 파일을 수정하고 code_change_only_directive_validation 테스트를 추가해 주세요.\noutputDir=/Users/foodtech/agentCompany/.agentCompany/work/work-b0f37397-1-20260225-205632160/plan/edb25086-ac9a-4638-8ab8-6108098c3998\nDoD:\n- Chief brief가 작성/확정되었다.\n- Lead/Member 실행 결과가 리뷰 완료되었다.\n- CEO 대시보드에 완료 상태가 반영되었다.",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_rejects_plan_command_with_verification_paths_without_concrete_scope()
     {
        let result = validate_code_change_only_directive(
            "Virtual AI Agent Company 자동 실행 지시.\nstage=PLAN\nworkId=work-b0f37397-1-20260225-205632160\nrole=strategy-chief\nagent=Strategy Chief\noperatingMode=governed\npolicyHash=789d9bec93b39b77\ntitle=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-fb0e8d1a-1-20260225-202938898)\noutputDir=/Users/foodtech/agentCompany/.agentCompany/work/work-b0f37397-1-20260225-205632160/plan/edb25086-ac9a-4638-8ab8-6108098c3998\nDoD:\n- 프로젝트 소스 파일(.agentCompany/ 밖) 1개 이상 변경(artifact-only 금지)\n- lead-member-execution.md, verification-log.md를 작성한다.\n검증:\n- bash scripts/verify-compound-integration.sh --help\n- web/src/features/runtime-control/model/runtime-stage.ts 의 isCompletedTaskStatus 확인\n- web/src/app/routes/dashboard.tsx 의 isCycleCompleted 확인",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
                assert!(message.contains("instruction에 코드 변경 범위"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_allows_plan_command_with_concrete_scope_and_verification_paths()
     {
        let result = validate_code_change_only_directive(
            "Virtual AI Agent Company 자동 실행 지시.\nstage=PLAN\nworkId=work-b0f37397-1-20260225-205632160\nrole=strategy-chief\nagent=Strategy Chief\noperatingMode=governed\npolicyHash=789d9bec93b39b77\ntitle=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-fb0e8d1a-1-20260225-202938898)\nscope=mcp-server/src/application/usecases/runtime_control.rs 파일을 수정하고 code_change_only_directive_validation 테스트를 추가해 주세요.\noutputDir=/Users/foodtech/agentCompany/.agentCompany/work/work-b0f37397-1-20260225-205632160/plan/edb25086-ac9a-4638-8ab8-6108098c3998\nDoD:\n- 프로젝트 소스 파일(.agentCompany/ 밖) 1개 이상 변경(artifact-only 금지)\n- lead-member-execution.md, verification-log.md를 작성한다.\n검증:\n- bash scripts/verify-compound-integration.sh --help\n- web/src/features/runtime-control/model/runtime-stage.ts 의 isCompletedTaskStatus 확인\n- web/src/app/routes/dashboard.tsx 의 isCycleCompleted 확인",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_rejects_latest_plan_follow_up_title_with_dod_without_concrete_scope()
     {
        let result = validate_code_change_only_directive(
            "Virtual AI Agent Company 자동 실행 지시.\nstage=PLAN\nworkId=work-57c94b05-1-20260225-212225417\nrole=strategy-chief\nagent=Strategy Chief\noperatingMode=governed\npolicyHash=789d9bec93b39b77\ntitle=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-b0f37397-1-20260225-205632160)\noutputDir=/Users/foodtech/agentCompany/.agentCompany/work/work-57c94b05-1-20260225-212225417/plan/edb25086-ac9a-4638-8ab8-6108098c3998\nDoD:\n- Chief brief가 작성/확정되었다.\n- Lead/Member 실행 결과가 리뷰 완료되었다.\n- CEO 대시보드에 완료 상태가 반영되었다.",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
                assert!(message.contains("instruction에 코드 변경 범위"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_allows_latest_plan_follow_up_title_with_dod_and_concrete_scope()
     {
        let result = validate_code_change_only_directive(
            "Virtual AI Agent Company 자동 실행 지시.\nstage=PLAN\nworkId=work-57c94b05-1-20260225-212225417\nrole=strategy-chief\nagent=Strategy Chief\noperatingMode=governed\npolicyHash=789d9bec93b39b77\ntitle=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-b0f37397-1-20260225-205632160)\nscope=mcp-server/src/application/usecases/runtime_control.rs 파일을 수정하고 code_change_only_directive_validation 테스트를 추가해 주세요.\noutputDir=/Users/foodtech/agentCompany/.agentCompany/work/work-57c94b05-1-20260225-212225417/plan/edb25086-ac9a-4638-8ab8-6108098c3998\nDoD:\n- Chief brief가 작성/확정되었다.\n- Lead/Member 실행 결과가 리뷰 완료되었다.\n- CEO 대시보드에 완료 상태가 반영되었다.",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_rejects_current_cycle_plan_follow_up_title_with_dod_without_concrete_scope()
     {
        let result = validate_code_change_only_directive(
            "Virtual AI Agent Company 자동 실행 지시.\nstage=PLAN\nworkId=work-db94ed2f-1-20260225-214958859\nrole=strategy-chief\nagent=Strategy Chief\noperatingMode=governed\npolicyHash=789d9bec93b39b77\ntitle=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-57c94b05-1-20260225-212225417)\noutputDir=/Users/foodtech/agentCompany/.agentCompany/work/work-db94ed2f-1-20260225-214958859/plan/edb25086-ac9a-4638-8ab8-6108098c3998\nDoD:\n- Chief brief가 작성/확정되었다.\n- Lead/Member 실행 결과가 리뷰 완료되었다.\n- CEO 대시보드에 완료 상태가 반영되었다.",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
                assert!(message.contains("instruction에 코드 변경 범위"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_allows_current_cycle_plan_follow_up_title_with_dod_and_concrete_scope()
     {
        let result = validate_code_change_only_directive(
            "Virtual AI Agent Company 자동 실행 지시.\nstage=PLAN\nworkId=work-db94ed2f-1-20260225-214958859\nrole=strategy-chief\nagent=Strategy Chief\noperatingMode=governed\npolicyHash=789d9bec93b39b77\ntitle=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-57c94b05-1-20260225-212225417)\nscope=mcp-server/src/application/usecases/runtime_control.rs 파일을 수정하고 code_change_only_directive_validation 테스트를 추가해 주세요.\noutputDir=/Users/foodtech/agentCompany/.agentCompany/work/work-db94ed2f-1-20260225-214958859/plan/edb25086-ac9a-4638-8ab8-6108098c3998\nDoD:\n- Chief brief가 작성/확정되었다.\n- Lead/Member 실행 결과가 리뷰 완료되었다.\n- CEO 대시보드에 완료 상태가 반영되었다.",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_rejects_work_command_title_with_dod_without_concrete_scope()
     {
        let result = validate_code_change_only_directive(
            "Virtual AI Agent Company 자동 실행 지시.\nstage=WORK\nworkId=work-fb0e8d1a-1-20260225-202938898\nrole=delivery-lead\nagent=lead\noperatingMode=governed\npolicyHash=789d9bec93b39b77\ntitle=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-754ae970-1-20260225-200415689)\nDoD:\n- Chief brief가 작성/확정되었다.\n- Lead/Member 실행 결과가 리뷰 완료되었다.\n- CEO 대시보드에 완료 상태가 반영되었다.",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
                assert!(message.contains("instruction에 코드 변경 범위"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_allows_work_command_title_with_dod_and_concrete_scope()
    {
        let result = validate_code_change_only_directive(
            "Virtual AI Agent Company 자동 실행 지시.\nstage=WORK\nworkId=work-fb0e8d1a-1-20260225-202938898\nrole=delivery-lead\nagent=lead\noperatingMode=governed\npolicyHash=789d9bec93b39b77\ntitle=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-754ae970-1-20260225-200415689)\nscope=mcp-server/src/application/usecases/runtime_control.rs 파일을 수정하고 테스트를 추가해 주세요.\nDoD:\n- Chief brief가 작성/확정되었다.\n- Lead/Member 실행 결과가 리뷰 완료되었다.\n- CEO 대시보드에 완료 상태가 반영되었다.",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_rejects_current_work_command_title_with_dod_without_concrete_scope()
     {
        let result = validate_code_change_only_directive(
            "Virtual AI Agent Company 자동 실행 지시.\nstage=WORK\nworkId=work-b0f37397-1-20260225-205632160\nrole=delivery-lead\nagent=lead\noperatingMode=governed\npolicyHash=789d9bec93b39b77\ntitle=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-fb0e8d1a-1-20260225-202938898)\noutputDir=/Users/foodtech/agentCompany/.agentCompany/work/work-b0f37397-1-20260225-205632160/work/a070da46-086c-4259-9274-f7671d48efdd\nDoD:\n- Chief brief가 작성/확정되었다.\n- Lead/Member 실행 결과가 리뷰 완료되었다.\n- CEO 대시보드에 완료 상태가 반영되었다.",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
                assert!(message.contains("instruction에 코드 변경 범위"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_allows_current_work_command_title_with_dod_and_concrete_scope()
     {
        let result = validate_code_change_only_directive(
            "Virtual AI Agent Company 자동 실행 지시.\nstage=WORK\nworkId=work-b0f37397-1-20260225-205632160\nrole=delivery-lead\nagent=lead\noperatingMode=governed\npolicyHash=789d9bec93b39b77\ntitle=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-fb0e8d1a-1-20260225-202938898)\nscope=mcp-server/src/application/usecases/runtime_control.rs 파일을 수정하고 code_change_only_directive_validation 테스트를 추가해 주세요.\noutputDir=/Users/foodtech/agentCompany/.agentCompany/work/work-b0f37397-1-20260225-205632160/work/a070da46-086c-4259-9274-f7671d48efdd\nDoD:\n- Chief brief가 작성/확정되었다.\n- Lead/Member 실행 결과가 리뷰 완료되었다.\n- CEO 대시보드에 완료 상태가 반영되었다.",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_rejects_latest_work_command_title_with_dod_without_concrete_scope()
     {
        let result = validate_code_change_only_directive(
            "Virtual AI Agent Company 자동 실행 지시.\nstage=WORK\nworkId=work-57c94b05-1-20260225-212225417\nrole=delivery-lead\nagent=lead\noperatingMode=governed\npolicyHash=789d9bec93b39b77\ntitle=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-b0f37397-1-20260225-205632160)\noutputDir=/Users/foodtech/agentCompany/.agentCompany/work/work-57c94b05-1-20260225-212225417/work/a070da46-086c-4259-9274-f7671d48efdd\nDoD:\n- Chief brief가 작성/확정되었다.\n- Lead/Member 실행 결과가 리뷰 완료되었다.\n- CEO 대시보드에 완료 상태가 반영되었다.",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
                assert!(message.contains("instruction에 코드 변경 범위"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_allows_latest_work_command_title_with_dod_and_concrete_scope()
     {
        let result = validate_code_change_only_directive(
            "Virtual AI Agent Company 자동 실행 지시.\nstage=WORK\nworkId=work-57c94b05-1-20260225-212225417\nrole=delivery-lead\nagent=lead\noperatingMode=governed\npolicyHash=789d9bec93b39b77\ntitle=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-b0f37397-1-20260225-205632160)\nscope=mcp-server/src/application/usecases/runtime_control.rs 파일을 수정하고 code_change_only_directive_validation 테스트를 추가해 주세요.\noutputDir=/Users/foodtech/agentCompany/.agentCompany/work/work-57c94b05-1-20260225-212225417/work/a070da46-086c-4259-9274-f7671d48efdd\nDoD:\n- Chief brief가 작성/확정되었다.\n- Lead/Member 실행 결과가 리뷰 완료되었다.\n- CEO 대시보드에 완료 상태가 반영되었다.",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_rejects_current_cycle_work_command_title_with_dod_without_concrete_scope()
     {
        let result = validate_code_change_only_directive(
            "Virtual AI Agent Company 자동 실행 지시.\nstage=WORK\nworkId=work-db94ed2f-1-20260225-214958859\nrole=delivery-lead\nagent=lead\noperatingMode=governed\npolicyHash=789d9bec93b39b77\ntitle=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-57c94b05-1-20260225-212225417)\noutputDir=/Users/foodtech/agentCompany/.agentCompany/work/work-db94ed2f-1-20260225-214958859/work/a070da46-086c-4259-9274-f7671d48efdd\nDoD:\n- Chief brief가 작성/확정되었다.\n- Lead/Member 실행 결과가 리뷰 완료되었다.\n- CEO 대시보드에 완료 상태가 반영되었다.",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
                assert!(message.contains("instruction에 코드 변경 범위"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_allows_current_cycle_work_command_title_with_dod_and_concrete_scope()
     {
        let result = validate_code_change_only_directive(
            "Virtual AI Agent Company 자동 실행 지시.\nstage=WORK\nworkId=work-db94ed2f-1-20260225-214958859\nrole=delivery-lead\nagent=lead\noperatingMode=governed\npolicyHash=789d9bec93b39b77\ntitle=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-57c94b05-1-20260225-212225417)\nscope=mcp-server/src/application/usecases/runtime_control.rs 파일을 수정하고 code_change_only_directive_validation 테스트를 추가해 주세요.\noutputDir=/Users/foodtech/agentCompany/.agentCompany/work/work-db94ed2f-1-20260225-214958859/work/a070da46-086c-4259-9274-f7671d48efdd\nDoD:\n- Chief brief가 작성/확정되었다.\n- Lead/Member 실행 결과가 리뷰 완료되었다.\n- CEO 대시보드에 완료 상태가 반영되었다.",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_rejects_review_command_title_with_dod_without_concrete_scope()
     {
        let result = validate_code_change_only_directive(
            "Virtual AI Agent Company 자동 실행 지시.\nstage=REVIEW\nworkId=work-fb0e8d1a-1-20260225-202938898\nrole=delivery-lead\nagent=lead\noperatingMode=governed\npolicyHash=789d9bec93b39b77\ntitle=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-754ae970-1-20260225-200415689)\noutputDir=/Users/foodtech/agentCompany/.agentCompany/work/work-fb0e8d1a-1-20260225-202938898/review/a070da46-086c-4259-9274-f7671d48efdd\nDoD:\n- Chief brief가 작성/확정되었다.\n- Lead/Member 실행 결과가 리뷰 완료되었다.\n- CEO 대시보드에 완료 상태가 반영되었다.",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
                assert!(message.contains("instruction에 코드 변경 범위"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_allows_review_command_title_with_dod_and_concrete_scope()
     {
        let result = validate_code_change_only_directive(
            "Virtual AI Agent Company 자동 실행 지시.\nstage=REVIEW\nworkId=work-fb0e8d1a-1-20260225-202938898\nrole=delivery-lead\nagent=lead\noperatingMode=governed\npolicyHash=789d9bec93b39b77\ntitle=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-754ae970-1-20260225-200415689)\nscope=mcp-server/src/application/usecases/runtime_control.rs 파일을 수정하고 테스트를 추가해 주세요.\noutputDir=/Users/foodtech/agentCompany/.agentCompany/work/work-fb0e8d1a-1-20260225-202938898/review/a070da46-086c-4259-9274-f7671d48efdd\nDoD:\n- Chief brief가 작성/확정되었다.\n- Lead/Member 실행 결과가 리뷰 완료되었다.\n- CEO 대시보드에 완료 상태가 반영되었다.",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_rejects_current_review_command_title_with_dod_without_concrete_scope()
     {
        let result = validate_code_change_only_directive(
            "Virtual AI Agent Company 자동 실행 지시.\nstage=REVIEW\nworkId=work-b0f37397-1-20260225-205632160\nrole=delivery-lead\nagent=lead\noperatingMode=governed\npolicyHash=789d9bec93b39b77\ntitle=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-fb0e8d1a-1-20260225-202938898)\noutputDir=/Users/foodtech/agentCompany/.agentCompany/work/work-b0f37397-1-20260225-205632160/review/a070da46-086c-4259-9274-f7671d48efdd\nDoD:\n- Chief brief가 작성/확정되었다.\n- Lead/Member 실행 결과가 리뷰 완료되었다.\n- CEO 대시보드에 완료 상태가 반영되었다.",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
                assert!(message.contains("instruction에 코드 변경 범위"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_allows_current_review_command_title_with_dod_and_concrete_scope()
     {
        let result = validate_code_change_only_directive(
            "Virtual AI Agent Company 자동 실행 지시.\nstage=REVIEW\nworkId=work-b0f37397-1-20260225-205632160\nrole=delivery-lead\nagent=lead\noperatingMode=governed\npolicyHash=789d9bec93b39b77\ntitle=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-fb0e8d1a-1-20260225-202938898)\nscope=mcp-server/src/application/usecases/runtime_control.rs 파일을 수정하고 code_change_only_directive_validation 테스트를 추가해 주세요.\noutputDir=/Users/foodtech/agentCompany/.agentCompany/work/work-b0f37397-1-20260225-205632160/review/a070da46-086c-4259-9274-f7671d48efdd\nDoD:\n- Chief brief가 작성/확정되었다.\n- Lead/Member 실행 결과가 리뷰 완료되었다.\n- CEO 대시보드에 완료 상태가 반영되었다.",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_rejects_latest_review_command_title_with_dod_without_concrete_scope()
     {
        let result = validate_code_change_only_directive(
            "Virtual AI Agent Company 자동 실행 지시.\nstage=REVIEW\nworkId=work-57c94b05-1-20260225-212225417\nrole=delivery-lead\nagent=lead\noperatingMode=governed\npolicyHash=789d9bec93b39b77\ntitle=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-b0f37397-1-20260225-205632160)\noutputDir=/Users/foodtech/agentCompany/.agentCompany/work/work-57c94b05-1-20260225-212225417/review/a070da46-086c-4259-9274-f7671d48efdd\nDoD:\n- Chief brief가 작성/확정되었다.\n- Lead/Member 실행 결과가 리뷰 완료되었다.\n- CEO 대시보드에 완료 상태가 반영되었다.",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
                assert!(message.contains("instruction에 코드 변경 범위"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_allows_latest_review_command_title_with_dod_and_concrete_scope()
     {
        let result = validate_code_change_only_directive(
            "Virtual AI Agent Company 자동 실행 지시.\nstage=REVIEW\nworkId=work-57c94b05-1-20260225-212225417\nrole=delivery-lead\nagent=lead\noperatingMode=governed\npolicyHash=789d9bec93b39b77\ntitle=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-b0f37397-1-20260225-205632160)\nscope=mcp-server/src/application/usecases/runtime_control.rs 파일을 수정하고 code_change_only_directive_validation 테스트를 추가해 주세요.\noutputDir=/Users/foodtech/agentCompany/.agentCompany/work/work-57c94b05-1-20260225-212225417/review/a070da46-086c-4259-9274-f7671d48efdd\nDoD:\n- Chief brief가 작성/확정되었다.\n- Lead/Member 실행 결과가 리뷰 완료되었다.\n- CEO 대시보드에 완료 상태가 반영되었다.",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_rejects_current_cycle_review_command_title_with_dod_without_concrete_scope()
     {
        let result = validate_code_change_only_directive(
            "Virtual AI Agent Company 자동 실행 지시.\nstage=REVIEW\nworkId=work-db94ed2f-1-20260225-214958859\nrole=delivery-lead\nagent=lead\noperatingMode=governed\npolicyHash=789d9bec93b39b77\ntitle=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-57c94b05-1-20260225-212225417)\noutputDir=/Users/foodtech/agentCompany/.agentCompany/work/work-db94ed2f-1-20260225-214958859/review/a070da46-086c-4259-9274-f7671d48efdd\nDoD:\n- Chief brief가 작성/확정되었다.\n- Lead/Member 실행 결과가 리뷰 완료되었다.\n- CEO 대시보드에 완료 상태가 반영되었다.",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
                assert!(message.contains("instruction에 코드 변경 범위"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_allows_current_cycle_review_command_title_with_dod_and_concrete_scope()
     {
        let result = validate_code_change_only_directive(
            "Virtual AI Agent Company 자동 실행 지시.\nstage=REVIEW\nworkId=work-db94ed2f-1-20260225-214958859\nrole=delivery-lead\nagent=lead\noperatingMode=governed\npolicyHash=789d9bec93b39b77\ntitle=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-57c94b05-1-20260225-212225417)\nscope=mcp-server/src/application/usecases/runtime_control.rs 파일을 수정하고 code_change_only_directive_validation 테스트를 추가해 주세요.\noutputDir=/Users/foodtech/agentCompany/.agentCompany/work/work-db94ed2f-1-20260225-214958859/review/a070da46-086c-4259-9274-f7671d48efdd\nDoD:\n- Chief brief가 작성/확정되었다.\n- Lead/Member 실행 결과가 리뷰 완료되었다.\n- CEO 대시보드에 완료 상태가 반영되었다.",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_rejects_newest_review_command_title_with_dod_without_concrete_scope()
     {
        let result = validate_code_change_only_directive(
            "Virtual AI Agent Company 자동 실행 지시.\nstage=REVIEW\nworkId=work-11e00859-1-20260225-221512036\nrole=delivery-lead\nagent=lead\noperatingMode=governed\npolicyHash=789d9bec93b39b77\ntitle=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-db94ed2f-1-20260225-214958859)\noutputDir=/Users/foodtech/agentCompany/.agentCompany/work/work-11e00859-1-20260225-221512036/review/a070da46-086c-4259-9274-f7671d48efdd\nDoD:\n- Chief brief가 작성/확정되었다.\n- Lead/Member 실행 결과가 리뷰 완료되었다.\n- CEO 대시보드에 완료 상태가 반영되었다.",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
                assert!(message.contains("instruction에 코드 변경 범위"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_allows_newest_review_command_title_with_dod_and_concrete_scope()
     {
        let result = validate_code_change_only_directive(
            "Virtual AI Agent Company 자동 실행 지시.\nstage=REVIEW\nworkId=work-11e00859-1-20260225-221512036\nrole=delivery-lead\nagent=lead\noperatingMode=governed\npolicyHash=789d9bec93b39b77\ntitle=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-db94ed2f-1-20260225-214958859)\nscope=mcp-server/src/application/usecases/runtime_control.rs 파일을 수정하고 code_change_only_directive_validation 테스트를 추가해 주세요.\noutputDir=/Users/foodtech/agentCompany/.agentCompany/work/work-11e00859-1-20260225-221512036/review/a070da46-086c-4259-9274-f7671d48efdd\nDoD:\n- Chief brief가 작성/확정되었다.\n- Lead/Member 실행 결과가 리뷰 완료되었다.\n- CEO 대시보드에 완료 상태가 반영되었다.",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_rejects_latest_compound_command_title_with_dod_without_concrete_scope()
     {
        let result = validate_code_change_only_directive(
            "Virtual AI Agent Company 자동 실행 지시.\nstage=COMPOUND\nworkId=work-57c94b05-1-20260225-212225417\nrole=strategy-chief\nagent=Strategy Chief\noperatingMode=governed\npolicyHash=789d9bec93b39b77\ntitle=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-b0f37397-1-20260225-205632160)\noutputDir=/Users/foodtech/agentCompany/.agentCompany/work/work-57c94b05-1-20260225-212225417/compound/edb25086-ac9a-4638-8ab8-6108098c3998\nDoD:\n- Chief brief가 작성/확정되었다.\n- Lead/Member 실행 결과가 리뷰 완료되었다.\n- CEO 대시보드에 완료 상태가 반영되었다.",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
                assert!(message.contains("instruction에 코드 변경 범위"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_allows_latest_compound_command_title_with_dod_and_concrete_scope()
     {
        let result = validate_code_change_only_directive(
            "Virtual AI Agent Company 자동 실행 지시.\nstage=COMPOUND\nworkId=work-57c94b05-1-20260225-212225417\nrole=strategy-chief\nagent=Strategy Chief\noperatingMode=governed\npolicyHash=789d9bec93b39b77\ntitle=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-b0f37397-1-20260225-205632160)\nscope=mcp-server/src/application/usecases/runtime_control.rs 파일을 수정하고 code_change_only_directive_validation 테스트를 추가해 주세요.\noutputDir=/Users/foodtech/agentCompany/.agentCompany/work/work-57c94b05-1-20260225-212225417/compound/edb25086-ac9a-4638-8ab8-6108098c3998\nDoD:\n- Chief brief가 작성/확정되었다.\n- Lead/Member 실행 결과가 리뷰 완료되었다.\n- CEO 대시보드에 완료 상태가 반영되었다.",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_rejects_member_work_command_for_current_origin_without_concrete_scope()
     {
        let result = validate_code_change_only_directive(
            "Virtual AI Agent Company 자동 실행 지시.\nstage=WORK\nworkId=work-fb0e8d1a-1-20260225-202938898\nrole=implementation-engineer\nagent=Member edb25086-ac9a-4638-8ab8-6108098c3998 1\noperatingMode=governed\npolicyHash=789d9bec93b39b77\ntitle=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-754ae970-1-20260225-200415689)\noutputDir=/Users/foodtech/agentCompany/.agentCompany/work/work-fb0e8d1a-1-20260225-202938898/work/c34162a7-8f9e-4be4-859a-4df4f2668653\nDoD:\n- Chief brief가 작성/확정되었다.\n- Lead/Member 실행 결과가 리뷰 완료되었다.\n- CEO 대시보드에 완료 상태가 반영되었다.",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
                assert!(message.contains("instruction에 코드 변경 범위"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_rejects_current_origin_title_with_source_change_dod_without_concrete_scope()
     {
        let result = validate_code_change_only_directive(
            "title=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-754ae970-1-20260225-200415689)\nDoD:\n- 프로젝트 소스 파일(.agentCompany/ 밖) 1개 이상 변경(artifact-only 금지)\n- lead-member-execution.md, verification-log.md를 작성한다.",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
                assert!(message.contains("instruction에 코드 변경 범위"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_allows_member_work_command_for_current_origin_with_concrete_scope()
     {
        let result = validate_code_change_only_directive(
            "Virtual AI Agent Company 자동 실행 지시.\nstage=WORK\nworkId=work-fb0e8d1a-1-20260225-202938898\nrole=implementation-engineer\nagent=Member edb25086-ac9a-4638-8ab8-6108098c3998 1\noperatingMode=governed\npolicyHash=789d9bec93b39b77\ntitle=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-754ae970-1-20260225-200415689)\nscope=mcp-server/src/application/usecases/runtime_control.rs 파일을 수정하고 code_change_only_directive_validation 테스트를 추가해 주세요.\noutputDir=/Users/foodtech/agentCompany/.agentCompany/work/work-fb0e8d1a-1-20260225-202938898/work/c34162a7-8f9e-4be4-859a-4df4f2668653\nDoD:\n- Chief brief가 작성/확정되었다.\n- Lead/Member 실행 결과가 리뷰 완료되었다.\n- CEO 대시보드에 완료 상태가 반영되었다.\n- 프로젝트 소스 파일(.agentCompany/ 밖) 1개 이상 변경(artifact-only 금지)\n검증:\n- bash scripts/verify-compound-integration.sh --help\n- web/src/features/runtime-control/model/runtime-stage.ts 의 isCompletedTaskStatus 확인\n- web/src/app/routes/dashboard.tsx 의 isCycleCompleted 확인",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_rejects_latest_member_work_command_title_with_dod_without_concrete_scope()
     {
        let result = validate_code_change_only_directive(
            "Virtual AI Agent Company 자동 실행 지시.\nstage=WORK\nworkId=work-57c94b05-1-20260225-212225417\nrole=implementation-engineer\nagent=Member edb25086-ac9a-4638-8ab8-6108098c3998 1\noperatingMode=governed\npolicyHash=789d9bec93b39b77\ntitle=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-b0f37397-1-20260225-205632160)\noutputDir=/Users/foodtech/agentCompany/.agentCompany/work/work-57c94b05-1-20260225-212225417/work/c34162a7-8f9e-4be4-859a-4df4f2668653\nDoD:\n- Chief brief가 작성/확정되었다.\n- Lead/Member 실행 결과가 리뷰 완료되었다.\n- CEO 대시보드에 완료 상태가 반영되었다.",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
                assert!(message.contains("instruction에 코드 변경 범위"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_allows_latest_member_work_command_title_with_dod_and_concrete_scope()
     {
        let result = validate_code_change_only_directive(
            "Virtual AI Agent Company 자동 실행 지시.\nstage=WORK\nworkId=work-57c94b05-1-20260225-212225417\nrole=implementation-engineer\nagent=Member edb25086-ac9a-4638-8ab8-6108098c3998 1\noperatingMode=governed\npolicyHash=789d9bec93b39b77\ntitle=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-b0f37397-1-20260225-205632160)\nscope=mcp-server/src/application/usecases/runtime_control.rs 파일을 수정하고 code_change_only_directive_validation 테스트를 추가해 주세요.\noutputDir=/Users/foodtech/agentCompany/.agentCompany/work/work-57c94b05-1-20260225-212225417/work/c34162a7-8f9e-4be4-859a-4df4f2668653\nDoD:\n- Chief brief가 작성/확정되었다.\n- Lead/Member 실행 결과가 리뷰 완료되었다.\n- CEO 대시보드에 완료 상태가 반영되었다.",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_rejects_current_cycle_member_work_command_title_with_dod_without_concrete_scope()
     {
        let result = validate_code_change_only_directive(
            "Virtual AI Agent Company 자동 실행 지시.\nstage=WORK\nworkId=work-db94ed2f-1-20260225-214958859\nrole=implementation-engineer\nagent=Member edb25086-ac9a-4638-8ab8-6108098c3998 1\noperatingMode=governed\npolicyHash=789d9bec93b39b77\ntitle=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-57c94b05-1-20260225-212225417)\noutputDir=/Users/foodtech/agentCompany/.agentCompany/work/work-db94ed2f-1-20260225-214958859/work/c34162a7-8f9e-4be4-859a-4df4f2668653\nDoD:\n- Chief brief가 작성/확정되었다.\n- Lead/Member 실행 결과가 리뷰 완료되었다.\n- CEO 대시보드에 완료 상태가 반영되었다.",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
                assert!(message.contains("instruction에 코드 변경 범위"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_allows_current_cycle_member_work_command_title_with_dod_and_concrete_scope()
     {
        let result = validate_code_change_only_directive(
            "Virtual AI Agent Company 자동 실행 지시.\nstage=WORK\nworkId=work-db94ed2f-1-20260225-214958859\nrole=implementation-engineer\nagent=Member edb25086-ac9a-4638-8ab8-6108098c3998 1\noperatingMode=governed\npolicyHash=789d9bec93b39b77\ntitle=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-57c94b05-1-20260225-212225417)\nscope=mcp-server/src/application/usecases/runtime_control.rs 파일을 수정하고 code_change_only_directive_validation 테스트를 추가해 주세요.\noutputDir=/Users/foodtech/agentCompany/.agentCompany/work/work-db94ed2f-1-20260225-214958859/work/c34162a7-8f9e-4be4-859a-4df4f2668653\nDoD:\n- Chief brief가 작성/확정되었다.\n- Lead/Member 실행 결과가 리뷰 완료되었다.\n- CEO 대시보드에 완료 상태가 반영되었다.",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_allows_current_origin_title_with_scope_and_source_change_dod()
     {
        let result = validate_code_change_only_directive(
            "title=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-754ae970-1-20260225-200415689)\nscope=mcp-server/src/application/usecases/runtime_control.rs 파일을 수정하고 테스트를 추가해 주세요.\nDoD:\n- 프로젝트 소스 파일(.agentCompany/ 밖) 1개 이상 변경(artifact-only 금지)\n- lead-member-execution.md, verification-log.md를 작성한다.",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_rejects_title_with_dod_source_change_evidence_without_concrete_scope()
     {
        let result = validate_code_change_only_directive(
            "title=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-b2552a91-1-20260225-190438202)\nDoD:\n- 프로젝트 소스 파일(.agentCompany/ 밖) 1개 이상 변경(artifact-only 금지)\n- review-report.md와 risk-register.md를 작성한다.",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
                assert!(message.contains("instruction에 코드 변경 범위"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_allows_title_with_scope_and_dod_source_change_evidence()
     {
        let result = validate_code_change_only_directive(
            "title=후속 작업 진행 요청: 이번 사이클부터 코드 변경형 작업만 허용한다. (related: work-b2552a91-1-20260225-190438202)\nscope=mcp-server/src/application/usecases/runtime_control.rs 파일을 수정하고 테스트를 추가해 주세요.\nDoD:\n- 프로젝트 소스 파일(.agentCompany/ 밖) 1개 이상 변경(artifact-only 금지)\n- review-report.md와 risk-register.md를 작성한다.",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_allows_goal_and_target_files_without_scope_line() {
        let result = validate_code_change_only_directive(
            "Wix처럼 홈페이지 빌더를 제공해줘\ngoal: 홈페이지 빌더 UI를 구현하고 typecheck까지 통과한다.\ntargetFiles: web/src/**\nverificationCommands: npm -C web run typecheck",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_allows_explicit_scope_with_patch_and_artifact_terms() {
        let result = validate_code_change_only_directive(
            "web/src/app/routes/dashboard.tsx 파일을 patch하고 outputDir 보고서를 정리해 주세요.",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_allows_jsx_scope_with_artifact_reporting() {
        let result = validate_code_change_only_directive(
            "App.jsx 파일을 수정하고 검증 보고서를 정리해 주세요.",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_allows_update_action_with_actionable_code_scope() {
        let result = validate_code_change_only_directive(
            "mcp-server/src/application/usecases/runtime_control.rs 파일을 업데이트하고 outputDir 보고서를 정리해 주세요.",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_allows_context_with_change_action() {
        let result =
            validate_code_change_only_directive("백엔드 버그를 수정해서 API 오류를 해결해 주세요.");
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_allows_resolve_action_with_explicit_scope() {
        let result = validate_code_change_only_directive(
            "mcp-server/src/application/usecases/runtime_control.rs 컴파일 오류를 해결하고 회귀 테스트를 정리해 주세요.",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_allows_strong_scope_context_with_artifact_reporting() {
        let result = validate_code_change_only_directive(
            "백엔드 API 함수를 수정하고 검증 보고서를 outputDir에 정리해 주세요.",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn code_change_only_directive_validation_rejects_english_policy_only_phrase_without_concrete_scope()
     {
        let result = validate_code_change_only_directive(
            "Only code changes are allowed. 코드를 수정해 주세요.",
        );
        match result {
            Err(ApplicationError::Validation(message)) => {
                assert!(message.contains("코드 변경형 작업만 허용"));
                assert!(message.contains("instruction에 코드 변경 범위"));
            }
            other => panic!("expected validation error, got {:?}", other),
        }
    }

    #[test]
    fn code_change_only_directive_validation_allows_english_policy_only_phrase_with_concrete_scope()
    {
        let result = validate_code_change_only_directive(
            "Only code changes are allowed. mcp-server/src/application/usecases/runtime_control.rs 파일을 수정해 주세요.",
        );
        assert!(result.is_ok());
    }

    #[test]
    fn extract_related_work_id_from_instruction_reads_marker_and_fields() {
        let marker_instruction = "[FOLLOW-UP:work-abc] COMPOUND 후속 작업 착수";
        assert_eq!(
            extract_related_work_id_from_instruction(marker_instruction),
            Some("work-abc".to_string())
        );

        let field_instruction = "- relatedWorkId: work-def\n- 목적: 후속 진행";
        assert_eq!(
            extract_related_work_id_from_instruction(field_instruction),
            Some("work-def".to_string())
        );
    }

    #[test]
    fn readjustment_task_includes_split_backlog_gate_for_runtime_control_scope() {
        let source = sample_task("runtime_control.rs 분할 백로그 승인 게이트 등록", &[]);
        let readjusted = build_readjustment_task(
            &source,
            "work-123-readjust-20260224-000000000".to_string(),
            "프로젝트 소스 변경(.agentCompany/ 밖) 또는 outputDir 산출물 변경이 감지되지 않았습니다.",
        );

        assert!(
            readjusted
                .title
                .starts_with("[READJUST:work-123] runtime_control.rs")
        );
        assert!(readjusted.dod.iter().any(|line| {
            line.contains("runtime_control.rs 분할 백로그")
                && line.contains("COMPOUND 후속 directive")
        }));
    }

    #[test]
    fn runtime_stop_cancellation_reason_detects_stop_all_and_requested_markers() {
        assert!(is_runtime_stop_cancellation_reason(
            "실행 취소: RUNTIME_STOP_ALL(requestId=req-1)"
        ));
        assert!(is_runtime_stop_cancellation_reason(
            "실행 취소: RUNTIME_STOP_REQUESTED(workdir=/tmp,wid=req-2)"
        ));
    }

    #[test]
    fn runtime_stop_cancellation_reason_ignores_general_failures() {
        assert!(!is_runtime_stop_cancellation_reason(""));
        assert!(!is_runtime_stop_cancellation_reason(
            "실행 실패: binary not found"
        ));
        assert!(!is_runtime_stop_cancellation_reason(
            "실행 종료: non-zero exit (exit_code=2)"
        ));
    }

    #[test]
    fn task_pause_cancellation_reason_detects_pause_request_marker() {
        assert!(is_task_pause_cancellation_reason(
            "실행 취소: TASK_PAUSE_REQUEST(workId=work-123, requestId=req-1)"
        ));
    }

    #[test]
    fn task_pause_cancellation_reason_ignores_non_pause_markers() {
        assert!(!is_task_pause_cancellation_reason(
            "실행 취소: RUNTIME_STOP_ALL(requestId=req-1)"
        ));
        assert!(!is_task_pause_cancellation_reason(
            "실행 종료: non-zero exit (exit_code=2)"
        ));
    }

    #[test]
    fn normalize_resume_target_status_maps_runtime_statuses() {
        assert_eq!(normalize_resume_target_status("planning"), Some("planning"));
        assert_eq!(normalize_resume_target_status("work"), Some("working"));
        assert_eq!(
            normalize_resume_target_status("reviewing"),
            Some("reviewing")
        );
        assert_eq!(
            normalize_resume_target_status("compounding"),
            Some("compounding")
        );
        assert_eq!(normalize_resume_target_status("blocked"), None);
    }

    #[test]
    fn infer_resume_status_from_pause_message_extracts_resume_status_token() {
        assert_eq!(
            infer_resume_status_from_pause_message(
                "task 일시정지 요청 수신: fromStatus=working resumeStatus=working"
            ),
            Some("working")
        );
        assert_eq!(
            infer_resume_status_from_pause_message("task 일시정지 요청 수신"),
            None
        );
    }

    #[test]
    fn auto_managed_lead_detection_accepts_runtime_generated_signature() {
        let auto_lead = sample_runtime_agent("lead", "Lead group-1", "자동 활성화된 팀 리드");
        assert!(is_auto_managed_lead(&auto_lead));
    }

    #[test]
    fn auto_managed_lead_detection_rejects_user_defined_lead() {
        let manual_lead = sample_runtime_agent("lead", "Frontend Lead", "사용자가 만든 리드");
        assert!(!is_auto_managed_lead(&manual_lead));
    }

    #[test]
    fn work_readjust_depth_counts_nested_suffixes() {
        assert_eq!(work_readjust_depth("work-123"), 0);
        assert_eq!(
            work_readjust_depth("work-123-readjust-20260225-010000000"),
            1
        );
        assert_eq!(
            work_readjust_depth("work-123-readjust-20260225-010000000-readjust-20260225-020000000"),
            2
        );
    }

    #[test]
    fn readjust_depth_limit_blocks_infinite_chain() {
        assert!(is_readjust_depth_within_limit("work-123", 3));
        assert!(is_readjust_depth_within_limit(
            "work-123-readjust-20260225-010000000-readjust-20260225-020000000",
            3
        ));
        assert!(!is_readjust_depth_within_limit(
            "work-123-readjust-20260225-010000000-readjust-20260225-020000000-readjust-20260225-030000000",
            3
        ));
    }
}
