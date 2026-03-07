use std::{
    collections::{HashMap, HashSet, VecDeque},
    env,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Arc, OnceLock},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use chrono::Utc;
use futures::future::join_all;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::{
    fs::{self, OpenOptions},
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader},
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
mod command_execution;
mod directive_routing;
mod experience_store;
mod follow_up;
mod knowledge_manifest;
mod member_score_policy;
mod organization_routing;
mod policy;
mod project_analyzer;
mod rag_context;
mod reasoning_engine;
mod reflection_engine;
mod reporting;
mod runtime_environment;
mod stage_prompting;
pub(crate) mod team_templates;
mod workstream_agent;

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
    build_org_chart_groups, build_work_execution_plan, find_first_agent,
    infer_org_level_from_role_name, org_level_priority, resolve_group_root_id,
    resolve_stage_executors, resolve_team_lead_id, sorted_agent_refs,
    summarize_work_execution_plan,
};
use self::policy::{
    ApprovalRuleDef, OPERATING_MODE_ADAPTIVE,
    ORG_LEVELS, RISK_LEVEL_HIGH, RISK_LEVEL_LOW, RISK_LEVEL_UNKNOWN,
    TRANSITION_COMPOUND_TO_CYCLE_END, allowed_command_org_levels, build_transition_key,
    has_approved_transition, has_user_approved_transition, load_approval_rules,
    normalize_operating_mode, normalize_risk_level, normalize_stage_name, normalize_transition_key,
    read_operating_mode_from_config, read_policy_hash_for_paths, read_runtime_guideline_content,
    read_runtime_policy_context, runtime_guideline_path_for_paths,
};
use self::rag_context::{
    RagStageContext, build_llm_guideline_excerpt_with_rag, build_template_stage_message_with_rag,
    reindex_rag_history_domain,
};
use self::reporting::{
    read_recent_metrics_events, summarize_context_warnings, summarize_member_score_tuning,
    summarize_reason_code_breakdown, summarize_stage_input_token_calibration,
    summarize_stage_input_tokens,
};
use self::runtime_environment::{
    discover_learning_engine_root, discover_rag_engine_root_runtime, format_exit_status_detail,
    is_binary_installed, resolve_rag_reindex_mode_runtime, resolve_uv_binary_runtime,
    should_emit_rag_progress_line,
};
use self::stage_prompting::build_auto_stage_command;

use crate::{
    application::{
        dto::{
            envelope::build_envelope,
            runtime::{
                ProviderStatusItem, RuntimeAgentGuidelineRoleItem, RuntimeAgentGuidelinesResponse,
                RuntimeAgentMessageResponse, RuntimeAgentStreamPayload, RuntimeApprovalRuleItem,
                RuntimeApprovalValidateApprover, RuntimeApprovalValidateResponse,
                RuntimeCommandResponse, RuntimeDirectiveDraftResponse, RuntimeDirectiveResponse,
                RuntimeDirectiveStatusResponse, RuntimeErrorPayload,
                RuntimeExecutionSettingsRequest, RuntimeExecutionSettingsResponse,
                RuntimeLogPayload, RuntimeMemberScorePolicyApplyResponse,
                RuntimeMemberScorePolicyApproveResponse, RuntimeMemberScorePolicyItem,
                RuntimeMemberScorePolicyPreviewResponse, RuntimeMemberScorePolicyRollbackResponse,
                RuntimeMetricsResponse, RuntimeMigrateAgentsResponse, RuntimeMigrateDetail,
                RuntimeOperatingModeResponse, RuntimeOrgChartNodeItem,
                RuntimeOrgChartResponse, RuntimeProvidersResponse, RuntimeScalingDecisionItem,
                RuntimeScalingLeadStatus, RuntimeScalingMembersStatus, RuntimeScalingPolicyItem,
                RuntimeScalingPolicyResponse, RuntimeScalingPolicySaveResponse,
                RuntimeScalingReconcileResponse, RuntimeScalingSocketPayload,
                RuntimeScalingStatusResponse, RuntimeSettingsResponse, RuntimeSnapshot,
                RuntimeUserApprovalResponse, RuntimeWorktreeDeleteResponse,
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
        InstructionPolicyContext, LiveStateFile, ROLE_PROMPT_VERSION, RuntimeEvent,
        ExecutionMode, RuntimeStateFile, STAGES, WorkTask, build_agent_instruction,
        default_stage_message, determine_execution_mode, role_prompt, stage_level, stage_prompt,
        stages_for_mode, transition_task_status, truncate_stream_payload, truncate_with_ellipsis,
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

#[derive(Debug, Clone, Default)]
struct HistoryReindexQueueState {
    running: bool,
    queued: bool,
}

#[derive(Debug, Clone)]
struct RagReindexDispatchArgs {
    rag_engine_root: PathBuf,
    uv_binary_arg: String,
    workdir: PathBuf,
    workdir_display: String,
    domain: Option<String>,
    push_tx: broadcast::Sender<WsPushEvent>,
}

#[derive(Debug, Default)]
struct RagReindexQueueState {
    running: bool,
    queued_keys: VecDeque<String>,
    queued_jobs: HashMap<String, RagReindexDispatchArgs>,
}

#[derive(Debug, Clone)]
struct CycleReportProgress {
    phase: String,
    message: String,
    updated_at: String,
}

static RAG_REINDEX_QUEUE: OnceLock<Mutex<RagReindexQueueState>> = OnceLock::new();
static HISTORY_REINDEX_QUEUE: OnceLock<Mutex<HashMap<String, HistoryReindexQueueState>>> =
    OnceLock::new();
static CYCLE_REPORT_PROGRESS: OnceLock<Mutex<HashMap<String, CycleReportProgress>>> =
    OnceLock::new();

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
const CAPACITY_CONTROLLER_EVALUATE: &str = "evaluate";
const CAPACITY_CONTROLLER_DRAIN: &str = "drain";
const CAPACITY_CONTROLLER_APPLY: &str = "apply";
const ROLE_TYPE_LEAD: &str = "lead";
const ROLE_TYPE_MEMBER: &str = "member";
const ACTION_UP: &str = "up";
const ACTION_DOWN: &str = "down";
const ACTION_ACTIVATE: &str = "activate";
const ACTION_DEACTIVATE: &str = "deactivate";
const RUNTIME_CONTROL_SPLIT_BACKLOG_BLOCKED_SUFFIX: &str = "::RUNTIME_CONTROL_SPLIT_BACKLOG";
const AUTO_MANAGED_LEAD_PERSONA_SUMMARY: &str = "자동 활성화된 팀 리드";
const AUTO_MANAGED_LEAD_DISPLAY_PREFIX: &str = "Lead ";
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
struct DirectiveStructuredFields {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    goal: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    target_files: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    verification_commands: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    non_goals: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    work_execution_mode: Option<String>,
}

impl DirectiveStructuredFields {
    fn is_empty(&self) -> bool {
        self.goal
            .as_deref()
            .map(|value| value.trim().is_empty())
            .unwrap_or(true)
            && self.target_files.is_empty()
            && self.verification_commands.is_empty()
            && self.non_goals.is_empty()
            && self.work_execution_mode.is_none()
    }
}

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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CapacityControllerStateFile {
    phase: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_evaluated_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_applied_at: Option<String>,
    #[serde(default)]
    draining_members: Vec<DrainingMemberState>,
}

impl Default for CapacityControllerStateFile {
    fn default() -> Self {
        Self {
            phase: CAPACITY_CONTROLLER_EVALUATE.to_string(),
            last_evaluated_at: None,
            last_applied_at: None,
            draining_members: vec![],
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DrainingMemberState {
    agent_id: String,
    chief_group_id: String,
    requested_at: String,
}

#[derive(Debug, Clone)]
struct CapacityGroupStats {
    queue_depth: usize,
    in_progress_work_orders: usize,
    risk_high_count: usize,
    weighted_backlog: usize,
    lead_active: bool,
    member_active: usize,
    member_draining: usize,
    chief_agent_id: Option<String>,
    lead_agent_ids: Vec<String>,
    member_agent_ids: Vec<String>,
}

#[derive(Debug, Clone)]
struct PlannedScalingDecision {
    role_type: String,
    action: String,
    delta: usize,
    reason: String,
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
        if agent.org_level != "orchestrator" && agent.org_level != "chief" && agent.reports_to.is_none() {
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
            let is_orch = bucket[index].org_level == "orchestrator" || bucket[index].org_level == "chief";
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
        let is_orch_level = bucket[index].org_level == "orchestrator" || bucket[index].org_level == "chief";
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
        let is_orch = bucket[index].org_level == "orchestrator" || bucket[index].org_level == "chief";
        if is_orch {
            let orch_count = bucket
                .iter()
                .filter(|agent| agent.org_level == "orchestrator" || agent.org_level == "chief")
                .count();
            if orch_count <= 1 {
                return Err(ApplicationError::Validation(
                    "최소 1명의 orchestrator는 고정 운영되어야 하므로 삭제할 수 없습니다.".to_string(),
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
                _ => fallback_orchestrator_parent.clone().filter(|id| id != &child.id),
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
        let file_candidates = scan_workdir_file_candidates(&normalized).await;
        let structured = parse_directive_structured_fields(&raw_instruction, &task_title);
        let (draft_fields, notices) = build_simple_mode_structured_fields(
            structured,
            &raw_instruction,
            &normalized_risk_level,
            &file_candidates,
        );
        let estimated_minutes = estimate_draft_minutes(
            &normalized_risk_level,
            &draft_fields.target_files,
            &draft_fields.verification_commands,
        );
        let preview_summary = Some(format!(
            "예상 소요 {}분 · 수정 범위 {}개 · 검증 명령 {}개",
            estimated_minutes,
            draft_fields.target_files.len(),
            draft_fields.verification_commands.len()
        ));
        let draft_instruction =
            merge_instruction_with_structured_fields(&raw_instruction, &draft_fields);
        validate_code_change_only_directive(&draft_instruction)?;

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

        Ok(RuntimeDirectiveDraftResponse {
            ok: true,
            source_instruction: raw_instruction,
            draft_instruction,
            goal: draft_fields.goal,
            target_files: draft_fields.target_files,
            verification_commands: draft_fields.verification_commands,
            non_goals: draft_fields.non_goals,
            preview_summary,
            estimated_minutes: Some(estimated_minutes),
            checklist_items: vec![
                "Scope(targetFiles) 경로를 확인했습니다.".to_string(),
                "Verification commands를 실행 가능한 명령으로 확인했습니다.".to_string(),
            ],
            notices,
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
        let mut structured_fields =
            parse_directive_structured_fields(&raw_instruction, &initial_task_title);
        if follow_up_policy_repeat {
            structured_fields = enforce_feature_development_structured_fields(structured_fields);
        }
        let normalized_instruction = if follow_up_policy_repeat {
            merge_instruction_with_forced_feature_conversion(&raw_instruction, &structured_fields)
        } else {
            raw_instruction.clone()
        };
        validate_required_structured_fields(&structured_fields)?;
        validate_code_change_only_directive(&normalized_instruction)?;
        let task_title = if follow_up_policy_repeat {
            truncate_with_ellipsis(&format!("기능개발 전환: {}", initial_task_title), 120)
        } else {
            initial_task_title.clone()
        };
        let directive_dod = build_directive_based_dod(&structured_fields, follow_up_policy_repeat);
        let structured_fields_for_record =
            (!structured_fields.is_empty()).then_some(structured_fields.clone());
        let normalized_priority = normalize_priority(&priority)?;
        let normalized_risk_level = normalize_risk_level(Some(risk_level))?;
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
                    let _ = evo_self.select_prompt_genome(&evo_workdir, &evo_work_id).await;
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
        self.ensure_fixed_orchestrator_agent(&normalized_key).await?;
        self.trigger_project_context_analysis(normalized.clone());
        self.trigger_rag_reindex_on_init(normalized.clone());
        self.start(normalized_key).await
    }

    async fn ensure_fixed_orchestrator_agent(&self, workdir_key: &str) -> Result<(), ApplicationError> {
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
        for worker in bucket.iter_mut().filter(|agent| agent.org_level == "worker") {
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
        let bucket = settings
            .workdirs
            .entry(normalized_key.clone())
            .or_default();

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
        let ctx_path = normalized.join(".agentCompany").join("project-context.json");
        let ctx = if ctx_path.exists() {
            let content = fs::read_to_string(&ctx_path).await.unwrap_or_default();
            serde_json::from_str::<project_analyzer::ProjectContext>(&content)
                .unwrap_or_default()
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
            ApplicationError::NotFound(format!(
                "팀 템플릿 '{template_id}'을 찾을 수 없습니다."
            ))
        })?;

        let new_agents = team_templates::instantiate_template_agents(&template);
        let mut settings = self.repository.read_user_agents().await?;
        let bucket = settings
            .workdirs
            .entry(normalized_key.clone())
            .or_default();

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
        let ctx_path = normalized.join(".agentCompany").join("project-context.json");
        let ctx = if ctx_path.exists() {
            let content = fs::read_to_string(&ctx_path).await.unwrap_or_default();
            serde_json::from_str::<project_analyzer::ProjectContext>(&content)
                .unwrap_or_default()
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
        let bucket = settings
            .workdirs
            .entry(normalized_key.clone())
            .or_default();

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
        let bucket = settings
            .workdirs
            .entry(normalized_key.clone())
            .or_default();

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
            let has_data = episodes.iter().any(|ep| ep.pre_confidence.is_some() && ep.post_confidence.is_some());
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
            return Err(ApplicationError::Runtime(
                "uv binary not found".to_string(),
            ));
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

        Ok(crate::application::dto::runtime::RuntimeLearningExtractResponse {
            success: true,
            message: stdout_str.trim().to_string(),
            summary,
        })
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

        Ok(crate::application::dto::runtime::RuntimeLearningStatsResponse {
            has_learning_engine,
            has_data: summary.is_some(),
            summary,
            features_size_bytes,
            rewards_size_bytes,
        })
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
            Some(model_dir.join("ppo_orchestrator.zip").to_string_lossy().to_string())
        } else {
            None
        };

        Ok(crate::application::dto::runtime::RuntimeLearningTrainResponse {
            success: true,
            message: stdout_str.trim().to_string(),
            model_path,
        })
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
                Ok(crate::application::dto::runtime::RuntimeLearningPredictResponse {
                    recommendation,
                    source,
                })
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
                Ok(crate::application::dto::runtime::RuntimeLearningPredictResponse {
                    recommendation: default_rec,
                    source: Some("default (no model)".to_string()),
                })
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
        let result = self.call_evo_subprocess(
            &norm_str,
            &["init", "--workdir", &norm_str, "--pop-size", &pop_str],
        ).await?;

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
        let result = self.call_evo_subprocess(
            &norm_str,
            &["select", "--workdir", &norm_str, "--work-id", &work_id, "--epsilon", &eps],
        ).await?;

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
        let result = self.call_evo_subprocess(
            &norm_str,
            &["evolve", "--workdir", &norm_str],
        ).await?;

        Ok(crate::application::dto::runtime::RuntimeEvoEvolveResponse {
            status: result["status"].as_str().unwrap_or("unknown").to_string(),
            generation: result["generation"].as_u64().unwrap_or(0) as u32,
            prev_best_fitness: result.get("prev_best_fitness").and_then(|v| v.as_f64()),
            prev_best_genome_id: result.get("prev_best_genome_id").and_then(|v| v.as_str()).map(String::from),
            new_best_genome_id: result.get("new_best_genome_id").and_then(|v| v.as_str()).map(String::from),
            elite_preserved: result.get("elite_preserved").and_then(|v| v.as_u64()).map(|v| v as u32),
            population_size: result.get("population_size").and_then(|v| v.as_u64()).map(|v| v as u32),
            message: result.get("message").and_then(|v| v.as_str()).map(String::from),
        })
    }

    /// 프롬프트 진화 현재 상태를 반환한다.
    pub async fn evo_status(
        &self,
        workdir: String,
    ) -> Result<crate::application::dto::runtime::RuntimeEvoStatusResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let norm_str = normalized.to_string_lossy().to_string();
        let result = self.call_evo_subprocess(
            &norm_str,
            &["status", "--workdir", &norm_str],
        ).await?;

        Ok(crate::application::dto::runtime::RuntimeEvoStatusResponse {
            initialized: result["initialized"].as_bool().unwrap_or(false),
            generation: result["generation"].as_u64().unwrap_or(0) as u32,
            population_size: result["population_size"].as_u64().unwrap_or(0) as u32,
            total_assignments: result.get("total_assignments").and_then(|v| v.as_u64()).map(|v| v as u32),
            best_genome_id: result.get("best_genome_id").and_then(|v| v.as_str()).map(String::from),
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
        match self.call_evo_subprocess(
            workdir,
            &["select", "--workdir", workdir, "--work-id", work_id, "--epsilon", "0.2"],
        ).await {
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
    ) -> Result<crate::application::dto::runtime::RuntimeMetaAnalyzeResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let norm_str = normalized.to_string_lossy().to_string();
        let result = self.call_meta_subprocess(
            &norm_str,
            &["analyze", "--workdir", &norm_str],
        ).await?;

        Ok(crate::application::dto::runtime::RuntimeMetaAnalyzeResponse {
            bottleneck_count: result["bottleneck_count"].as_u64().unwrap_or(0) as u32,
            bottlenecks: result.get("bottlenecks").cloned().unwrap_or_default(),
            directive_count: result["directive_count"].as_u64().unwrap_or(0) as u32,
            directives: result.get("directives").cloned().unwrap_or_default(),
        })
    }

    /// Self-Directive 및 A/B 테스트 현황 조회.
    pub async fn meta_status(
        &self,
        workdir: String,
    ) -> Result<crate::application::dto::runtime::RuntimeMetaStatusResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let norm_str = normalized.to_string_lossy().to_string();
        let result = self.call_meta_subprocess(
            &norm_str,
            &["status", "--workdir", &norm_str],
        ).await?;

        Ok(crate::application::dto::runtime::RuntimeMetaStatusResponse {
            total_directives: result["total_directives"].as_u64().unwrap_or(0) as u32,
            pending: result["pending"].as_u64().unwrap_or(0) as u32,
            approved: result["approved"].as_u64().unwrap_or(0) as u32,
            executed: result["executed"].as_u64().unwrap_or(0) as u32,
            rejected: result["rejected"].as_u64().unwrap_or(0) as u32,
            directives: result.get("directives").cloned().unwrap_or_default(),
            ab_tests: result.get("ab_tests").cloned().unwrap_or_default(),
        })
    }

    /// Self-Directive 승인 (CEO Human-in-the-loop).
    pub async fn meta_approve(
        &self,
        workdir: String,
        directive_id: String,
    ) -> Result<crate::application::dto::runtime::RuntimeMetaApproveResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let norm_str = normalized.to_string_lossy().to_string();
        let result = self.call_meta_subprocess(
            &norm_str,
            &["approve", "--workdir", &norm_str, "--directive-id", &directive_id],
        ).await?;

        Ok(crate::application::dto::runtime::RuntimeMetaApproveResponse {
            status: result["status"].as_str().unwrap_or("unknown").to_string(),
            directive_id: result["directive_id"].as_str().unwrap_or("").to_string(),
            directive_text: result.get("directive_text").and_then(|v| v.as_str()).map(String::from),
            title: result.get("title").and_then(|v| v.as_str()).map(String::from),
            target_files: result.get("target_files").and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|v| v.as_str().map(String::from)).collect()),
            dod: result.get("dod").and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|v| v.as_str().map(String::from)).collect()),
            verification_commands: result.get("verification_commands").and_then(|v| v.as_array())
                .map(|arr| arr.iter().filter_map(|v| v.as_str().map(String::from)).collect()),
        })
    }

    /// Self-Directive 거부.
    pub async fn meta_reject(
        &self,
        workdir: String,
        directive_id: String,
    ) -> Result<crate::application::dto::runtime::RuntimeMetaApproveResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let norm_str = normalized.to_string_lossy().to_string();
        let result = self.call_meta_subprocess(
            &norm_str,
            &["reject", "--workdir", &norm_str, "--directive-id", &directive_id],
        ).await?;

        Ok(crate::application::dto::runtime::RuntimeMetaApproveResponse {
            status: result["status"].as_str().unwrap_or("unknown").to_string(),
            directive_id: result["directive_id"].as_str().unwrap_or("").to_string(),
            directive_text: None,
            title: None,
            target_files: None,
            dod: None,
            verification_commands: None,
        })
    }

    /// A/B 테스트 생성 (baseline 기록).
    pub async fn meta_ab_create(
        &self,
        workdir: String,
        directive_id: String,
    ) -> Result<crate::application::dto::runtime::RuntimeMetaABResponse, ApplicationError> {
        let normalized = normalize_workdir(&workdir)?;
        let norm_str = normalized.to_string_lossy().to_string();
        let result = self.call_meta_subprocess(
            &norm_str,
            &["ab-create", "--workdir", &norm_str, "--directive-id", &directive_id],
        ).await?;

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
        let result = self.call_meta_subprocess(
            &norm_str,
            &["ab-eval", "--workdir", &norm_str, "--test-id", &test_id],
        ).await?;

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

async fn trim_ndjson_file(path: &Path, max_entries: usize) -> Result<(), ApplicationError> {
    if max_entries == 0 {
        return Ok(());
    }
    if !path.exists() {
        return Ok(());
    }

    let raw = fs::read_to_string(path).await?;
    let mut lines = raw
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .map(ToOwned::to_owned)
        .collect::<Vec<_>>();
    if lines.len() <= max_entries {
        return Ok(());
    }
    let start = lines.len().saturating_sub(max_entries);
    lines = lines[start..].to_vec();
    let output = format!("{}\n", lines.join("\n"));
    fs::write(path, output).await?;
    Ok(())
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

fn scaling_policy_path(paths: &RuntimePaths) -> PathBuf {
    paths.company_dir.join("state").join("capacity-policy.json")
}

fn capacity_controller_state_path(paths: &RuntimePaths) -> PathBuf {
    paths
        .company_dir
        .join("state")
        .join("capacity-controller.json")
}

fn scaling_log_path(paths: &RuntimePaths) -> PathBuf {
    paths.company_dir.join("logs").join("scaling.ndjson")
}

fn default_scaling_policy(_operating_mode: &str) -> RuntimeScalingPolicyItem {
    RuntimeScalingPolicyItem {
        min_members: 0,
        max_members: 6,
        target_throughput_per_member: 2,
        evaluation_interval_sec: 60,
        cooldown_sec: 600,
    }
}

async fn read_scaling_policy_for_paths(
    paths: &RuntimePaths,
    operating_mode: &str,
) -> Result<RuntimeScalingPolicyItem, ApplicationError> {
    let path = scaling_policy_path(paths);
    if !path.exists() {
        let default = default_scaling_policy(operating_mode);
        write_scaling_policy_for_paths(paths, &default).await?;
        return Ok(default);
    }

    let raw = fs::read_to_string(&path).await?;
    let parsed = serde_json::from_str::<RuntimeScalingPolicyItem>(&raw)
        .unwrap_or_else(|_| default_scaling_policy(operating_mode));
    Ok(parsed)
}

async fn write_scaling_policy_for_paths(
    paths: &RuntimePaths,
    policy: &RuntimeScalingPolicyItem,
) -> Result<(), ApplicationError> {
    let path = scaling_policy_path(paths);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).await?;
    }
    let encoded = serde_json::to_string_pretty(policy)?;
    fs::write(path, format!("{encoded}\n")).await?;
    Ok(())
}

async fn read_capacity_controller_state_for_paths(
    paths: &RuntimePaths,
) -> Result<CapacityControllerStateFile, ApplicationError> {
    let path = capacity_controller_state_path(paths);
    if !path.exists() {
        let default = CapacityControllerStateFile::default();
        write_capacity_controller_state_for_paths(paths, &default).await?;
        return Ok(default);
    }

    let raw = fs::read_to_string(&path).await?;
    let parsed = serde_json::from_str::<CapacityControllerStateFile>(&raw)
        .unwrap_or_else(|_| CapacityControllerStateFile::default());
    Ok(parsed)
}

async fn write_capacity_controller_state_for_paths(
    paths: &RuntimePaths,
    state: &CapacityControllerStateFile,
) -> Result<(), ApplicationError> {
    let path = capacity_controller_state_path(paths);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).await?;
    }
    let encoded = serde_json::to_string_pretty(state)?;
    fs::write(path, format!("{encoded}\n")).await?;
    Ok(())
}

async fn append_scaling_log_event(
    paths: &RuntimePaths,
    event: Value,
    max_entries: usize,
) -> Result<(), ApplicationError> {
    let path = scaling_log_path(paths);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).await?;
    }
    let encoded = serde_json::to_string(&event)?;
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .await?;
    file.write_all(encoded.as_bytes()).await?;
    file.write_all(b"\n").await?;
    file.flush().await?;
    trim_ndjson_file(&path, max_entries).await?;
    Ok(())
}

fn normalize_priority(value: &str) -> Result<String, ApplicationError> {
    let normalized = value.trim().to_lowercase();
    match normalized.as_str() {
        "low" | "medium" | "high" => Ok(normalized),
        _ => Err(ApplicationError::Validation(format!(
            "priority는 low|medium|high 중 하나여야 합니다: {}",
            value
        ))),
    }
}

fn preferred_provider_for_org_level(org_level: &str) -> &'static str {
    match org_level.trim().to_lowercase().as_str() {
        "orchestrator" | "chief" => "claude",
        "worker" | "lead" | "member" => "codex",
        _ => "codex",
    }
}

fn resolve_default_agent_provider(org_level: &str) -> String {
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

fn normalize_reason_token(raw: &str) -> String {
    raw.chars()
        .filter(|value| value.is_ascii_alphanumeric())
        .map(|value| value.to_ascii_lowercase())
        .collect::<String>()
}

fn normalize_failure_kind_label(raw: &str) -> Option<String> {
    let trimmed = raw
        .trim()
        .trim_matches(|ch: char| matches!(ch, '`' | '"' | '\''));
    if trimmed.is_empty() {
        return None;
    }

    let canonical = match normalize_reason_token(trimmed).as_str() {
        "directivefieldmissing" => Some("DirectiveFieldMissing"),
        "planartifactmissing" => Some("PlanArtifactMissing"),
        "leadhandoffinvalid" => Some("LeadHandoffInvalid"),
        "ragcontextmissing" | "ragmissing" | "ragcontextexpectedmissing" => {
            Some("RagContextMissing")
        }
        "branchchanged" | "branchdrift" => Some("BranchChanged"),
        "forbiddentemplate" => Some("ForbiddenTemplate"),
        "artifactonly" => Some("ArtifactOnly"),
        "scopeviolation" => Some("ScopeViolation"),
        "targetfilecoveragelow" => Some("TargetFileCoverageLow"),
        "verificationcommandmissing" => Some("VerificationCommandMissing"),
        "verificationcommandspawnfailed" => Some("VerificationCommandSpawnFailed"),
        "verificationcommandtimeout" => Some("VerificationCommandTimeout"),
        "verificationcommandfailed" => Some("VerificationCommandFailed"),
        "followupdirectivesubmitfailed" | "followupautosubmitfailed" => {
            Some("FollowUpDirectiveSubmitFailed")
        }
        "unknown" => Some("Unknown"),
        _ => None,
    }?;
    Some(canonical.to_string())
}

fn normalize_reason_code_label(raw: &str) -> Option<String> {
    if let Some(normalized_failure_kind) = normalize_failure_kind_label(raw) {
        return Some(normalized_failure_kind);
    }

    let trimmed = raw
        .trim()
        .trim_matches(|ch: char| matches!(ch, '`' | '"' | '\''));
    if trimmed.is_empty() {
        return None;
    }

    let canonical = match normalize_reason_token(trimmed).as_str() {
        "codecontextmissing" | "codemissing" => "CodeContextMissing",
        "plancontextmissing" | "planmissing" => "PlanContextMissing",
        "projectcontextmissing" | "projectmissing" => "ProjectContextMissing",
        "outofscopepath" => "OutOfScopePath",
        "targetfilesempty" => "TargetFilesEmpty",
        "projectcontextnomatch" => "ProjectContextNoMatch",
        "rustcargotomlmissing" => "RustCargoTomlMissing",
        "nodepackagejsonmissing" => "NodePackageJsonMissing",
        "nodepackagejsonparseerror" => "NodePackageJsonParseError",
        "nodescriptsmissing" => "NodeScriptsMissing",
        "pythonconfigmissing" => "PythonConfigMissing",
        "unsupportedtargetextensions" => "UnsupportedTargetExtensions",
        "followupdirectivesubmitfailed" | "followupautosubmitfailed" => {
            "FollowUpDirectiveSubmitFailed"
        }
        _ => trimmed,
    };
    Some(canonical.to_string())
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

/// Phase 54: Estimate directive complexity and return a warning message if it exceeds threshold.
fn estimate_directive_complexity(instruction: &str) -> Option<String> {
    const COMPLEXITY_KEYWORDS: &[&str] = &[
        "전체",
        "모든",
        "리팩터",
        "마이그레이션",
        "리팩토링",
        "모두",
        "전면",
        "아키텍처",
        "redesign",
        "refactor",
        "migrate",
        "all",
        "entire",
        "complete overhaul",
    ];
    let word_count = instruction.split_whitespace().count();
    let keyword_hits = COMPLEXITY_KEYWORDS
        .iter()
        .filter(|kw| instruction.contains(**kw))
        .count();
    if word_count > 100 || keyword_hits >= 2 {
        Some("지시가 복잡합니다. Chief가 작업을 세분화하도록 합니다.".to_string())
    } else {
        None
    }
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

fn normalize_task_risk(task: &WorkTask) -> String {
    task.risk_level
        .as_ref()
        .map(|value| value.trim().to_lowercase())
        .filter(|value| value == RISK_LEVEL_LOW || value == RISK_LEVEL_HIGH)
        .unwrap_or_else(|| RISK_LEVEL_UNKNOWN.to_string())
}

fn compute_capacity_group_stats(
    agents: &[RuntimeUserAgent],
    tasks: &[WorkTask],
    draining_members: &[DrainingMemberState],
) -> HashMap<String, CapacityGroupStats> {
    let reports_to_map = build_effective_reports_to_map(agents);
    let mut group_by_agent = HashMap::<String, String>::new();
    let mut groups = HashMap::<String, CapacityGroupStats>::new();

    for agent in agents {
        let group_id = resolve_group_root_id(&agent.id, &reports_to_map);
        group_by_agent.insert(agent.id.clone(), group_id.clone());
        let entry = groups
            .entry(group_id.clone())
            .or_insert(CapacityGroupStats {
                queue_depth: 0,
                in_progress_work_orders: 0,
                risk_high_count: 0,
                weighted_backlog: 0,
                lead_active: false,
                member_active: 0,
                member_draining: 0,
                chief_agent_id: None,
                lead_agent_ids: vec![],
                member_agent_ids: vec![],
            });

        match agent.org_level.as_str() {
            "orchestrator" | "chief" => {
                if entry.chief_agent_id.is_none() {
                    entry.chief_agent_id = Some(agent.id.clone());
                }
            }
            "worker" | "lead" | "member" => {
                entry.member_active += 1;
                entry.member_agent_ids.push(agent.id.clone());
            }
            _ => {}
        }
    }

    let resolved_single_group = if groups.len() == 1 {
        groups.keys().next().cloned()
    } else {
        None
    };

    for task in tasks {
        let matched_assignee = resolve_runtime_agent(agents, &task.assignee)
            .ok()
            .flatten()
            .map(|agent| agent.id.clone());
        let group_id = matched_assignee
            .as_ref()
            .and_then(|agent_id| group_by_agent.get(agent_id))
            .cloned()
            .or_else(|| resolved_single_group.clone());
        let Some(group_id) = group_id else {
            continue;
        };
        let Some(group) = groups.get_mut(group_id.as_str()) else {
            continue;
        };

        let state = task_state_bucket(&task.status);
        let risk_level = normalize_task_risk(task);
        if state == "queue" {
            group.queue_depth += 1;
        }
        if state == "in-progress" {
            group.in_progress_work_orders += 1;
        }
        if state != "done" {
            if risk_level == RISK_LEVEL_HIGH {
                group.risk_high_count += 1;
                group.weighted_backlog += 3;
            } else {
                group.weighted_backlog += 1;
            }
        }
    }

    for draining in draining_members {
        if let Some(group) = groups.get_mut(draining.chief_group_id.as_str()) {
            group.member_draining += 1;
        }
    }

    groups
}

fn first_chief_group_id(agents: &[RuntimeUserAgent]) -> Option<String> {
    let reports_to = build_effective_reports_to_map(agents);
    sorted_agent_refs(agents)
        .into_iter()
        .find(|agent| agent.org_level == "orchestrator" || agent.org_level == "chief")
        .map(|agent| resolve_group_root_id(&agent.id, &reports_to))
}

fn build_scaling_status_response(
    workdir: &str,
    chief_group_id: &str,
    stats: Option<&CapacityGroupStats>,
    controller_state: &CapacityControllerStateFile,
    policy: &RuntimeScalingPolicyItem,
) -> RuntimeScalingStatusResponse {
    if let Some(group) = stats {
        let throughput = std::cmp::max(1, policy.target_throughput_per_member as usize);
        let mut desired = ((group.weighted_backlog as f64) / throughput as f64).ceil() as usize;
        desired = desired.max(policy.min_members as usize);
        desired = desired.min(policy.max_members as usize);
        return RuntimeScalingStatusResponse {
            workdir: workdir.to_string(),
            chief_group_id: chief_group_id.to_string(),
            queue_depth: group.queue_depth,
            in_progress_work_orders: group.in_progress_work_orders,
            risk_high_count: group.risk_high_count,
            lead: RuntimeScalingLeadStatus {
                required: group.risk_high_count > 0
                    || group.in_progress_work_orders >= 2
                    || group.queue_depth >= 3,
                active: group.lead_active,
            },
            members: RuntimeScalingMembersStatus {
                desired,
                active: group.member_active,
                draining: group.member_draining,
            },
            controller_state: controller_state.phase.clone(),
            last_evaluated_at: controller_state.last_evaluated_at.clone(),
        };
    }

    RuntimeScalingStatusResponse {
        workdir: workdir.to_string(),
        chief_group_id: chief_group_id.to_string(),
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
        controller_state: controller_state.phase.clone(),
        last_evaluated_at: controller_state.last_evaluated_at.clone(),
    }
}

fn build_reconcile_decisions(
    stats: &CapacityGroupStats,
    policy: &RuntimeScalingPolicyItem,
) -> Vec<PlannedScalingDecision> {
    let mut decisions = Vec::<PlannedScalingDecision>::new();
    let throughput = std::cmp::max(1, policy.target_throughput_per_member as usize);
    let mut desired_member_count =
        ((stats.weighted_backlog as f64) / (throughput as f64)).ceil() as usize;
    desired_member_count = desired_member_count.max(policy.min_members as usize);
    desired_member_count = desired_member_count.min(policy.max_members as usize);
    let required_lead =
        stats.risk_high_count > 0 || stats.in_progress_work_orders >= 2 || stats.queue_depth >= 3;
    if required_lead && !stats.lead_active {
        decisions.push(PlannedScalingDecision {
            role_type: ROLE_TYPE_LEAD.to_string(),
            action: ACTION_ACTIVATE.to_string(),
            delta: 1,
            reason: "lead-required-by-load".to_string(),
        });
    }
    if !required_lead
        && stats.lead_active
        && stats.in_progress_work_orders <= 1
        && stats.risk_high_count == 0
    {
        decisions.push(PlannedScalingDecision {
            role_type: ROLE_TYPE_LEAD.to_string(),
            action: ACTION_DEACTIVATE.to_string(),
            delta: 1,
            reason: "lead-idle-deactivate".to_string(),
        });
    }

    if desired_member_count > stats.member_active {
        decisions.push(PlannedScalingDecision {
            role_type: ROLE_TYPE_MEMBER.to_string(),
            action: ACTION_UP.to_string(),
            delta: (desired_member_count - stats.member_active).min(1),
            reason: "weighted-backlog-over-target".to_string(),
        });
    } else if desired_member_count < stats.member_active && stats.risk_high_count == 0 {
        decisions.push(PlannedScalingDecision {
            role_type: ROLE_TYPE_MEMBER.to_string(),
            action: ACTION_DOWN.to_string(),
            delta: (stats.member_active - desired_member_count).min(1),
            reason: "idle-capacity-drain".to_string(),
        });
    }

    decisions
}

fn choose_parent_for_new_member(
    chief_group_id: &str,
    agents: &[RuntimeUserAgent],
) -> Option<String> {
    // Workers report directly to orchestrator
    find_first_agent(agents, |agent| agent.id == chief_group_id)
        .map(|agent| agent.id.clone())
}

fn resolve_scaling_apply_event_type(applied: &[RuntimeScalingDecisionItem]) -> &'static str {
    if applied.is_empty() {
        return "scaling.evaluated";
    }

    if applied
        .iter()
        .any(|decision| decision.role_type == ROLE_TYPE_LEAD && decision.action == ACTION_ACTIVATE)
    {
        return "lead.activated";
    }
    if applied.iter().any(|decision| {
        decision.role_type == ROLE_TYPE_LEAD && decision.action == ACTION_DEACTIVATE
    }) {
        return "lead.deactivated";
    }
    if applied.iter().any(|decision| decision.action == ACTION_UP) {
        return "scaling.up";
    }
    if applied
        .iter()
        .any(|decision| decision.action == ACTION_DOWN)
    {
        return "scaling.down";
    }
    "scaling.evaluated"
}

fn is_auto_managed_lead(agent: &RuntimeUserAgent) -> bool {
    if agent.org_level != "worker" && agent.org_level != "lead" {
        return false;
    }

    let persona = agent.persona_summary.trim();
    if persona == AUTO_MANAGED_LEAD_PERSONA_SUMMARY {
        return true;
    }

    agent
        .display_name
        .starts_with(AUTO_MANAGED_LEAD_DISPLAY_PREFIX)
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

fn resolve_runtime_agent<'a>(
    agents: &'a [RuntimeUserAgent],
    value: &str,
) -> Result<Option<&'a RuntimeUserAgent>, ApplicationError> {
    let needle = value.trim();
    if needle.is_empty() {
        return Ok(None);
    }

    let id_matches: Vec<&RuntimeUserAgent> = agents
        .iter()
        .filter(|agent| agent.id.eq_ignore_ascii_case(needle))
        .collect();
    if id_matches.len() > 1 {
        return Err(ApplicationError::Validation(format!(
            "agent 식별이 모호합니다(id 중복): {}",
            needle
        )));
    }
    if let Some(agent) = id_matches.first() {
        return Ok(Some(*agent));
    }

    let mut alias_matches: Vec<&RuntimeUserAgent> = Vec::new();
    let mut seen_ids: HashSet<&str> = HashSet::new();
    for agent in agents.iter().filter(|agent| {
        agent.role_name.eq_ignore_ascii_case(needle)
            || agent.display_name.eq_ignore_ascii_case(needle)
    }) {
        if seen_ids.insert(agent.id.as_str()) {
            alias_matches.push(agent);
        }
    }

    if alias_matches.is_empty() {
        return Ok(None);
    }
    if alias_matches.len() > 1 {
        let candidates = alias_matches
            .iter()
            .map(|agent| format!("{}({}/{})", agent.id, agent.display_name, agent.role_name))
            .collect::<Vec<_>>()
            .join(", ");
        return Err(ApplicationError::Validation(format!(
            "agent 식별이 모호합니다: {} (candidates: {})",
            needle, candidates
        )));
    }

    Ok(alias_matches.first().copied())
}

fn normalize_agent_field(value: &str, field: &str) -> Result<String, ApplicationError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(ApplicationError::Validation(format!(
            "{field}는 비어있지 않은 문자열이어야 합니다."
        )));
    }

    Ok(trimmed.to_string())
}

fn strip_instruction_list_prefix(line: &str) -> &str {
    let trimmed = line.trim_start();
    for prefix in ["- ", "* ", "+ "] {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            return rest.trim_start();
        }
    }

    if let Some((head, rest)) = trimmed.split_once(". ")
        && head.chars().all(|ch| ch.is_ascii_digit())
    {
        return rest.trim_start();
    }
    if let Some((head, rest)) = trimmed.split_once(") ")
        && head.chars().all(|ch| ch.is_ascii_digit())
    {
        return rest.trim_start();
    }

    trimmed
}

fn normalize_instruction_key(raw: &str) -> String {
    raw.chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .collect::<String>()
        .to_lowercase()
}

fn extract_related_work_id_from_instruction(instruction: &str) -> Option<String> {
    let lowered = instruction.to_lowercase();
    let marker_prefix = "[follow-up:";
    if let Some(start) = lowered.find(marker_prefix) {
        let rest = &instruction[start + marker_prefix.len()..];
        if let Some(end) = rest.find(']') {
            let candidate = rest[..end].trim();
            if !candidate.is_empty() {
                return Some(candidate.to_string());
            }
        }
    }

    for raw_line in instruction.lines() {
        let line = strip_instruction_list_prefix(raw_line).trim();
        if line.is_empty() {
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let normalized_key = normalize_instruction_key(key);
        if !matches!(
            normalized_key.as_str(),
            "relatedworkid" | "originworkid" | "related"
        ) {
            continue;
        }

        let candidate = value
            .split_whitespace()
            .next()
            .map(|token| {
                token
                    .trim_matches(|ch: char| matches!(ch, '`' | ',' | '.' | ')' | '(' | '"' | '\''))
            })
            .unwrap_or("")
            .trim();
        if !candidate.is_empty() {
            return Some(candidate.to_string());
        }
    }

    None
}

fn strip_follow_up_metadata_tail(value: &str) -> String {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    let lowered = trimmed.to_lowercase();
    let metadata_tokens = [
        " - originworkid:",
        " - relatedworkid:",
        " - origintitle:",
        " - relatedtitle:",
        " - internalmarker:",
        " | originworkid:",
        " | relatedworkid:",
        " | origintitle:",
        " | relatedtitle:",
        " | internalmarker:",
    ];

    let mut cut_index = trimmed.len();
    for token in metadata_tokens {
        if let Some(index) = lowered.find(token) {
            cut_index = cut_index.min(index);
        }
    }

    let candidate = trimmed[..cut_index].trim();
    if candidate.is_empty() {
        trimmed.to_string()
    } else {
        candidate.to_string()
    }
}

fn build_task_title_from_instruction(instruction: &str) -> String {
    let mut headline = instruction
        .lines()
        .map(strip_instruction_list_prefix)
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or("")
        .to_string();

    let lowered = headline.to_lowercase();
    if lowered.starts_with("[follow-up:")
        && let Some(end) = headline.find(']')
    {
        headline = headline[end + 1..].trim().to_string();
    }
    headline = strip_follow_up_metadata_tail(&headline);

    headline = headline.replace("COMPOUND 후속 작업 착수", "후속 작업 진행");
    if headline.is_empty() {
        headline = "새 작업".to_string();
    }

    if let Some(related_work_id) = extract_related_work_id_from_instruction(instruction) {
        let normalized_related = related_work_id.trim();
        if !normalized_related.is_empty() {
            let headline_lower = headline.to_lowercase();
            if !headline_lower.contains("related:")
                && !headline_lower.contains("관련:")
                && !headline.contains(normalized_related)
            {
                headline = format!("{headline} (related: {normalized_related})");
            }
        }
    }

    truncate_with_ellipsis(&headline, 120)
}

fn normalize_structured_directive_key(raw: &str) -> String {
    raw.trim()
        .to_lowercase()
        .chars()
        .filter(|ch| ch.is_alphanumeric() || (*ch >= '가' && *ch <= '힣'))
        .collect::<String>()
}

fn parse_structured_directive_kv_line(line: &str) -> Option<(String, String)> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }

    let mut stripped = trimmed;
    loop {
        let normalized = strip_markdown_checkbox_prefix(strip_ordered_list_prefix(
            strip_unordered_list_prefix(stripped),
        ));
        if normalized == stripped {
            break;
        }
        stripped = normalized;
    }
    if stripped.is_empty() {
        return None;
    }

    for delimiter in ['=', ':', '：'] {
        let Some(index) = stripped.find(delimiter) else {
            continue;
        };
        let key = stripped[..index].trim();
        let value = stripped[index + delimiter.len_utf8()..].trim();
        if key.is_empty() || value.is_empty() {
            continue;
        }
        return Some((key.to_string(), value.to_string()));
    }

    None
}

fn split_structured_directive_values(raw: &str) -> Vec<String> {
    let mut values = Vec::<String>::new();
    let mut current = String::new();
    let mut chars = raw.chars().peekable();
    let mut in_single_quote = false;
    let mut in_double_quote = false;
    let mut escaped_in_double_quote = false;

    while let Some(ch) = chars.next() {
        if escaped_in_double_quote {
            current.push(ch);
            escaped_in_double_quote = false;
            continue;
        }

        match ch {
            '\\' if in_double_quote => {
                current.push(ch);
                escaped_in_double_quote = true;
            }
            '\'' if !in_double_quote => {
                in_single_quote = !in_single_quote;
                current.push(ch);
            }
            '"' if !in_single_quote => {
                in_double_quote = !in_double_quote;
                current.push(ch);
            }
            '\n' | ',' | ';' if !in_single_quote && !in_double_quote => {
                push_split_structured_value(&mut values, &current);
                current.clear();
            }
            '|' if !in_single_quote
                && !in_double_quote
                && should_split_structured_pipe(&current, chars.peek().copied()) =>
            {
                push_split_structured_value(&mut values, &current);
                current.clear();
            }
            _ => current.push(ch),
        }
    }

    push_split_structured_value(&mut values, &current);
    values
}

fn should_split_structured_pipe(current: &str, next: Option<char>) -> bool {
    let prev_is_whitespace = current
        .chars()
        .last()
        .map(|ch| ch.is_whitespace())
        .unwrap_or(true);
    let next_is_whitespace = next.map(|ch| ch.is_whitespace()).unwrap_or(true);
    prev_is_whitespace || next_is_whitespace
}

fn push_split_structured_value(values: &mut Vec<String>, raw: &str) {
    let normalized = strip_instruction_list_prefix(raw)
        .trim()
        .trim_matches(|ch: char| matches!(ch, '`' | '"' | '\''))
        .trim()
        .to_string();
    if !normalized.is_empty() {
        values.push(normalized);
    }
}

fn push_unique_structured_value(
    values: &mut Vec<String>,
    value: &str,
    max_items: usize,
    max_chars: usize,
) {
    let normalized = value.trim();
    if normalized.is_empty() {
        return;
    }
    let compacted = truncate_with_ellipsis(normalized, max_chars);
    let dedupe_key = compacted.to_lowercase();
    if values
        .iter()
        .any(|existing| existing.to_lowercase() == dedupe_key)
    {
        return;
    }
    if values.len() >= max_items {
        return;
    }
    values.push(compacted);
}

fn is_goal_field_key(key: &str) -> bool {
    matches!(
        key,
        "goal" | "goals" | "objective" | "objectives" | "목표" | "핵심목표" | "성과목표"
    )
}

fn is_target_files_field_key(key: &str) -> bool {
    matches!(
        key,
        "targetfiles"
            | "targetfile"
            | "files"
            | "file"
            | "scope"
            | "codechangescope"
            | "수정대상파일경로"
            | "수정대상파일"
            | "대상파일"
            | "변경범위"
            | "코드변경범위"
    )
}

fn is_verification_field_key(key: &str) -> bool {
    matches!(
        key,
        "verificationcommands"
            | "verificationcommand"
            | "verification"
            | "verify"
            | "testcommands"
            | "testcommand"
            | "검증"
            | "검증명령"
            | "테스트명령"
            | "테스트검증명령"
    )
}

fn is_non_goals_field_key(key: &str) -> bool {
    matches!(
        key,
        "nongoals"
            | "nongoal"
            | "outofscope"
            | "outscope"
            | "nonobjective"
            | "비범위"
            | "제외범위"
            | "비목표"
    )
}

fn is_execution_mode_field_key(key: &str) -> bool {
    matches!(
        key,
        "workexecutionmode"
            | "executionmode"
            | "workmode"
            | "routingmode"
            | "agentmode"
            | "forcesingle"
            | "forcemulti"
            | "단일실행"
            | "멀티실행"
            | "실행모드"
    )
}

fn is_repeat_confirmation_field_key(key: &str) -> bool {
    matches!(
        key,
        "confirmrepeat"
            | "repeatconfirm"
            | "repeatconfirmed"
            | "followupconfirm"
            | "followuprepeatconfirm"
    )
}

fn parse_boolish(value: &str) -> bool {
    matches!(
        value.trim().to_lowercase().as_str(),
        "1" | "true" | "yes" | "y" | "on" | "확인" | "승인"
    )
}

fn normalize_work_execution_mode(value: &str) -> Option<String> {
    let normalized = value.trim().to_lowercase();
    match normalized.as_str() {
        "single" | "single-member" | "single_member" | "singlemember" | "단일" | "단일실행" => {
            Some("single".to_string())
        }
        "multi" | "multi-agent" | "multi_agent" | "multiagent" | "병렬" | "멀티" | "멀티실행" => {
            Some("multi".to_string())
        }
        "auto" | "자동" => Some("auto".to_string()),
        _ => None,
    }
}

fn looks_like_target_file_hint(value: &str) -> bool {
    let normalized = value.trim().to_lowercase();
    if normalized.is_empty() {
        return false;
    }

    normalized.contains("src/")
        || normalized.contains("mcp-server/")
        || normalized.contains("web/src/")
        || normalized.contains("*.rs")
        || normalized.contains("*.ts")
        || normalized.contains("*.tsx")
        || normalized.contains(".rs")
        || normalized.contains(".ts")
        || normalized.contains(".tsx")
        || normalized.contains("**")
}

fn looks_like_verification_command_hint(value: &str) -> bool {
    let normalized = value.trim();
    if normalized.is_empty() {
        return false;
    }
    let first = normalized
        .split_whitespace()
        .next()
        .unwrap_or("")
        .to_lowercase();
    matches!(
        first.as_str(),
        "npm"
            | "pnpm"
            | "yarn"
            | "cargo"
            | "uv"
            | "pytest"
            | "python"
            | "bash"
            | "sh"
            | "go"
            | "node"
            | "./gradlew"
            | "gradle"
    ) || normalized.contains(" test")
        || normalized.contains(" typecheck")
        || normalized.contains(" lint")
        || normalized.contains("verify")
}

fn parse_directive_structured_fields(
    instruction: &str,
    task_title: &str,
) -> DirectiveStructuredFields {
    let mut fields = DirectiveStructuredFields {
        goal: None,
        target_files: Vec::new(),
        verification_commands: Vec::new(),
        non_goals: Vec::new(),
        work_execution_mode: None,
    };

    for raw_line in instruction.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }

        if let Some((key, value)) = parse_structured_directive_kv_line(trimmed) {
            let normalized_key = normalize_structured_directive_key(&key);
            if is_goal_field_key(&normalized_key) {
                if fields.goal.is_none() {
                    fields.goal = Some(truncate_with_ellipsis(value.trim(), 220));
                }
                continue;
            }
            if is_target_files_field_key(&normalized_key) {
                for item in split_structured_directive_values(&value) {
                    push_unique_structured_value(&mut fields.target_files, &item, 8, 160);
                }
                continue;
            }
            if is_verification_field_key(&normalized_key) {
                for item in split_structured_directive_values(&value) {
                    push_unique_structured_value(&mut fields.verification_commands, &item, 8, 180);
                }
                continue;
            }
            if is_non_goals_field_key(&normalized_key) {
                for item in split_structured_directive_values(&value) {
                    push_unique_structured_value(&mut fields.non_goals, &item, 6, 180);
                }
                continue;
            }
            if is_execution_mode_field_key(&normalized_key) {
                if normalized_key == "forcesingle" {
                    if parse_boolish(&value) {
                        fields.work_execution_mode = Some("single".to_string());
                    }
                    continue;
                }
                if normalized_key == "forcemulti" {
                    if parse_boolish(&value) {
                        fields.work_execution_mode = Some("multi".to_string());
                    }
                    continue;
                }
                if let Some(mode) = normalize_work_execution_mode(&value) {
                    fields.work_execution_mode = Some(mode);
                }
                continue;
            }
        }

        let normalized_line = strip_markdown_checkbox_prefix(strip_ordered_list_prefix(
            strip_unordered_list_prefix(trimmed),
        ))
        .trim();
        if normalized_line.is_empty() {
            continue;
        }

        if fields.goal.is_none()
            && (normalized_line.contains("목표")
                || normalized_line.to_lowercase().contains("goal")
                || normalized_line.to_lowercase().contains("objective"))
            && let Some((_, value)) = parse_structured_directive_kv_line(normalized_line)
        {
            fields.goal = Some(truncate_with_ellipsis(value.trim(), 220));
            continue;
        }

        if looks_like_target_file_hint(normalized_line) {
            push_unique_structured_value(&mut fields.target_files, normalized_line, 8, 160);
            continue;
        }

        if looks_like_verification_command_hint(normalized_line)
            && (normalized_line.to_lowercase().contains("test")
                || normalized_line.to_lowercase().contains("verify")
                || normalized_line.to_lowercase().contains("typecheck")
                || normalized_line.to_lowercase().contains("lint")
                || normalized_line.to_lowercase().contains("cargo")
                || normalized_line.to_lowercase().contains("npm")
                || normalized_line.to_lowercase().contains("pnpm"))
        {
            push_unique_structured_value(
                &mut fields.verification_commands,
                normalized_line,
                8,
                180,
            );
            continue;
        }

        let lowered = normalized_line.to_lowercase();
        if lowered.contains("비범위")
            || lowered.contains("제외")
            || lowered.contains("non-goal")
            || lowered.contains("non goal")
            || lowered.contains("out of scope")
        {
            push_unique_structured_value(&mut fields.non_goals, normalized_line, 6, 180);
        }
    }

    if fields.goal.is_none() {
        let trimmed_title = task_title.trim();
        if !trimmed_title.is_empty() && trimmed_title != "새 작업" {
            fields.goal = Some(truncate_with_ellipsis(trimmed_title, 220));
        }
    }

    fields
}

fn contains_any_token(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| haystack.contains(needle))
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

/// P3: 한글 키워드를 영어 파일 힌트로 변환한다.
/// 한글 지시는 `contains()`로 파일 경로와 매칭이 어려우므로 영어 동의어로 치환 후 토큰 탐색.
fn translate_korean_keywords(text: &str) -> String {
    const MAPPINGS: &[(&str, &str)] = &[
        ("대시보드", "dashboard"),
        ("에이전트", "agent"),
        ("지시", "directive"),
        ("런타임", "runtime"),
        ("설정", "settings config"),
        ("프롬프트", "prompt"),
        ("보고서", "report"),
        ("사이클", "cycle"),
        ("단계", "stage"),
        ("승인", "approval"),
        ("검증", "verification"),
        ("실행", "execution"),
        ("로그", "log"),
        ("토큰", "token"),
        ("벤치마크", "benchmark"),
        ("메트릭", "metric"),
        ("워크스페이스", "workspace"),
        ("파이프라인", "pipeline"),
        ("임베딩", "embedding"),
        ("검색", "search retrieval"),
        ("인덱스", "index"),
        ("지식베이스", "knowledge"),
        ("사용자", "user"),
        ("화면", "ui screen"),
        ("버튼", "button"),
        ("모달", "modal"),
        ("카드", "card"),
        ("목록", "list"),
        ("테이블", "table"),
        ("차트", "chart"),
        ("알림", "notification"),
        ("조직", "organization"),
        ("페르소나", "persona"),
        ("에러", "error"),
        ("버그", "bug"),
        ("개선", "improve"),
        ("추가", "add"),
        ("수정", "fix update"),
        ("삭제", "delete remove"),
    ];
    let mut result = text.to_string();
    for (korean, english) in MAPPINGS {
        result = result.replace(korean, english);
    }
    result
}

fn infer_simple_mode_target_files(instruction: &str, file_candidates: &[String]) -> Vec<String> {
    // P3: 한글 키워드를 영어로 변환한 뒤 토큰 추출 (한글은 파일 경로 contains 매칭 실패)
    let translated = translate_korean_keywords(instruction);
    let normalized = translated.to_lowercase();

    // Try to match instruction keywords against actual file paths from git
    if !file_candidates.is_empty() {
        // Extract meaningful tokens from instruction (words 3+ chars, skip common stop words)
        let stop_words = [
            "the",
            "and",
            "for",
            "with",
            "that",
            "this",
            "from",
            "into",
            "해서",
            "하고",
            "하면",
            "에서",
            "으로",
            "를",
            "을",
            "의",
            "이",
            "가",
            "하다",
            "한다",
            "했다",
            "하세요",
            "합니다",
            "있다",
            "있는",
        ];
        let tokens: Vec<&str> = normalized
            .split(|ch: char| !ch.is_alphanumeric() && ch != '-' && ch != '_' && ch != '.')
            .filter(|token| token.len() >= 3 && !stop_words.contains(token))
            .collect();

        let matched: Vec<String> = file_candidates
            .iter()
            .filter(|path| {
                let path_lower = path.to_lowercase();
                tokens.iter().any(|token| path_lower.contains(*token))
            })
            .take(8)
            .cloned()
            .collect();

        if !matched.is_empty() {
            return matched;
        }
    }

    // Fallback: glob patterns based on keyword detection
    let frontend_tokens = [
        "frontend",
        "ui",
        "ux",
        "dashboard",
        "component",
        "react",
        "web/",
        ".tsx",
        ".ts",
        "화면",
        "페이지",
        "프론트",
    ];
    let backend_tokens = [
        "backend",
        "api",
        "server",
        "runtime",
        "mcp",
        "rust",
        ".rs",
        "도메인",
        "엔드포인트",
        "백엔드",
    ];
    let rag_tokens = [
        "rag",
        "retrieval",
        "index",
        "embedding",
        "knowledge-base",
        "knowledge base",
    ];

    let mut targets = Vec::<String>::new();
    if contains_any_token(&normalized, &backend_tokens) {
        targets.push("mcp-server/src/**".to_string());
    }
    if contains_any_token(&normalized, &frontend_tokens) {
        targets.push("web/src/**".to_string());
    }
    if contains_any_token(&normalized, &rag_tokens) {
        targets.push("rag-engine/**".to_string());
        targets.push("knowledge-base/**".to_string());
    }

    if targets.is_empty() {
        targets.push("mcp-server/src/**".to_string());
        targets.push("web/src/**".to_string());
    }

    targets
}

fn infer_simple_mode_verification_commands(target_files: &[String]) -> Vec<String> {
    let normalized_paths = target_files
        .iter()
        .map(|path| path.to_lowercase())
        .collect::<Vec<_>>();
    let has_backend_scope = normalized_paths
        .iter()
        .any(|path| path.contains("mcp-server/") || path.ends_with(".rs") || path.contains(".rs"));
    let has_frontend_scope = normalized_paths.iter().any(|path| {
        path.contains("web/")
            || path.ends_with(".ts")
            || path.ends_with(".tsx")
            || path.contains(".ts")
            || path.contains(".tsx")
            || path.contains(".css")
    });
    let has_rag_scope = normalized_paths
        .iter()
        .any(|path| path.contains("rag-engine/") || path.contains("knowledge-base/"));

    let mut commands = Vec::<String>::new();
    if has_backend_scope {
        commands.push("cargo test --no-fail-fast -p mcp-server".to_string());
    }
    if has_frontend_scope {
        commands.push("npm -C web run -s typecheck".to_string());
    }
    if has_rag_scope {
        commands.push("uv run --project rag-engine rag-engine/cli.py status".to_string());
    }

    if commands.is_empty() {
        commands.push("cargo test --no-fail-fast -p mcp-server".to_string());
        commands.push("npm -C web run -s typecheck".to_string());
    }

    commands
}

fn infer_simple_mode_non_goals(risk_level: &str) -> Vec<String> {
    let mut items = vec![
        "요청 범위를 벗어난 파일/모듈은 변경하지 않는다.".to_string(),
        "정책 문구/산출물만 수정하고 코드 변경 없이 종료하지 않는다.".to_string(),
    ];
    if risk_level == RISK_LEVEL_HIGH {
        items.push("DB 스키마/운영 인프라 변경은 이번 지시 범위에서 제외한다.".to_string());
    }
    items
}

fn estimate_draft_minutes(
    risk_level: &str,
    target_files: &[String],
    verification_commands: &[String],
) -> u32 {
    let mut estimate = 20u32;
    estimate = estimate.saturating_add((target_files.len().min(8) as u32) * 9);
    estimate = estimate.saturating_add((verification_commands.len().min(6) as u32) * 7);

    match risk_level.trim().to_lowercase().as_str() {
        RISK_LEVEL_HIGH => estimate = estimate.saturating_add(25),
        "medium" => estimate = estimate.saturating_add(12),
        _ => {}
    }

    estimate.clamp(20, 240)
}

fn build_simple_mode_structured_fields(
    mut fields: DirectiveStructuredFields,
    instruction: &str,
    risk_level: &str,
    file_candidates: &[String],
) -> (DirectiveStructuredFields, Vec<String>) {
    let mut notices = Vec::<String>::new();

    if fields
        .goal
        .as_deref()
        .map(|value| value.trim().is_empty())
        .unwrap_or(true)
    {
        let title = build_task_title_from_instruction(instruction);
        let normalized = instruction.to_lowercase();
        let bug_tokens = [
            "bug", "fix", "오류", "버그", "에러", "error", "crash", "실패", "broken",
        ];
        let feature_tokens = [
            "feature",
            "add",
            "implement",
            "추가",
            "기능",
            "구현",
            "신규",
            "new",
        ];
        let refactor_tokens = [
            "refactor",
            "cleanup",
            "리팩토링",
            "정리",
            "개선",
            "optimize",
            "최적화",
        ];
        let generated_goal = if contains_any_token(&normalized, &bug_tokens) {
            format!(
                "{} — 버그 재현 및 근본 원인 수정 후 테스트 통과까지 완료한다.",
                title
            )
        } else if contains_any_token(&normalized, &feature_tokens) {
            format!("{} — 기능 구현 후 빌드·타입체크 통과까지 완료한다.", title)
        } else if contains_any_token(&normalized, &refactor_tokens) {
            format!(
                "{} — 리팩토링 후 기존 테스트 통과 및 동작 보존까지 완료한다.",
                title
            )
        } else {
            "요청한 기능/버그 수정을 코드 변경과 검증으로 완료한다.".to_string()
        };
        fields.goal = Some(generated_goal);
        notices.push("goal 초안을 자동 생성했습니다.".to_string());
    }

    if fields.target_files.is_empty() {
        for item in infer_simple_mode_target_files(instruction, file_candidates) {
            push_unique_structured_value(&mut fields.target_files, &item, 8, 160);
        }
        notices.push("scope(targetFiles) 초안을 자동 생성했습니다.".to_string());
    }

    if fields.verification_commands.is_empty() {
        for item in infer_simple_mode_verification_commands(&fields.target_files) {
            push_unique_structured_value(&mut fields.verification_commands, &item, 8, 180);
        }
        notices.push("verificationCommands 초안을 자동 생성했습니다.".to_string());
    }

    if fields.non_goals.is_empty() {
        for item in infer_simple_mode_non_goals(risk_level) {
            push_unique_structured_value(&mut fields.non_goals, &item, 6, 180);
        }
        notices.push("nonGoals 초안을 자동 생성했습니다.".to_string());
    }

    (fields, notices)
}

fn is_follow_up_instruction(instruction: &str) -> bool {
    let normalized = instruction.to_lowercase();
    normalized.contains("[follow-up:")
        || normalized.contains("후속 작업 진행 요청")
        || normalized.contains("relatedworkid")
}

fn parse_follow_up_repeat_confirmation(instruction: &str) -> bool {
    let normalized = instruction.to_lowercase();
    if normalized.contains("[confirm-repeat]") || normalized.contains("confirm_repeat=true") {
        return true;
    }

    for raw_line in instruction.lines() {
        let Some((key, value)) = parse_structured_directive_kv_line(raw_line) else {
            continue;
        };
        let normalized_key = normalize_structured_directive_key(&key);
        if is_repeat_confirmation_field_key(&normalized_key) && parse_boolish(&value) {
            return true;
        }
    }

    false
}

fn normalize_follow_up_similarity_title(title: &str) -> String {
    let trimmed = title.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    let without_related = strip_follow_up_metadata_tail(trimmed);
    let without_prefix = without_related
        .trim()
        .strip_prefix("후속 작업 진행 요청:")
        .or_else(|| without_related.trim().strip_prefix("후속 작업 진행 요청"))
        .map(str::trim)
        .unwrap_or_else(|| without_related.trim());

    let lowered = without_prefix.to_lowercase();
    let mut compact = String::new();
    for ch in lowered.chars() {
        if ch.is_alphanumeric() || (ch >= '가' && ch <= '힣') {
            compact.push(ch);
        }
    }
    compact
}

fn follow_up_titles_are_similar(left: &str, right: &str) -> bool {
    let left_compact = normalize_follow_up_similarity_title(left);
    let right_compact = normalize_follow_up_similarity_title(right);
    if left_compact.is_empty() || right_compact.is_empty() {
        return false;
    }
    if left_compact == right_compact {
        return true;
    }
    if left_compact.contains(&right_compact) || right_compact.contains(&left_compact) {
        return true;
    }

    let left_tokens = tokenize_alnum(&left_compact);
    let right_tokens = tokenize_alnum(&right_compact);
    if left_tokens.is_empty() || right_tokens.is_empty() {
        return false;
    }

    let left_set = left_tokens.into_iter().collect::<HashSet<_>>();
    let right_set = right_tokens.into_iter().collect::<HashSet<_>>();
    let overlap = left_set.intersection(&right_set).count();
    let left_ratio = overlap as f64 / left_set.len() as f64;
    let right_ratio = overlap as f64 / right_set.len() as f64;

    left_ratio >= 0.7 && right_ratio >= 0.7
}

fn normalize_follow_up_similarity_body(instruction: &str) -> String {
    let mut parts = Vec::<String>::new();
    for raw_line in instruction.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some((key, value)) = parse_structured_directive_kv_line(trimmed) {
            let normalized_key = normalize_structured_directive_key(&key);
            if matches!(
                normalized_key.as_str(),
                "relatedworkid"
                    | "relatedtitle"
                    | "internalmarker"
                    | "confirmrepeat"
                    | "repeatconfirm"
                    | "followupconfirm"
            ) {
                continue;
            }
            parts.push(value);
            continue;
        }
        parts.push(trimmed.to_string());
    }

    let raw = if parts.is_empty() {
        instruction.to_string()
    } else {
        parts.join(" ")
    };
    let normalized = strip_policy_only_hints(&raw.to_lowercase());
    normalized
        .chars()
        .map(|ch| {
            if ch.is_alphanumeric() || (ch >= '가' && ch <= '힣') {
                ch
            } else {
                ' '
            }
        })
        .collect::<String>()
}

fn follow_up_bodies_are_similar(left: &str, right: &str) -> bool {
    let left_tokens = tokenize_alnum(&normalize_follow_up_similarity_body(left))
        .into_iter()
        .filter(|token| token.len() >= 3)
        .collect::<HashSet<_>>();
    let right_tokens = tokenize_alnum(&normalize_follow_up_similarity_body(right))
        .into_iter()
        .filter(|token| token.len() >= 3)
        .collect::<HashSet<_>>();
    if left_tokens.is_empty() || right_tokens.is_empty() {
        return false;
    }

    let overlap = left_tokens.intersection(&right_tokens).count();
    let left_ratio = overlap as f64 / left_tokens.len() as f64;
    let right_ratio = overlap as f64 / right_tokens.len() as f64;
    left_ratio >= 0.65 && right_ratio >= 0.65
}

fn find_repeated_follow_up_directive_id(
    directives: &[DirectiveRecord],
    candidate_instruction: &str,
    candidate_title: &str,
) -> Option<String> {
    let related = extract_related_work_id_from_instruction(candidate_instruction);

    directives
        .iter()
        .filter(|directive| is_active_directive_status_for_follow_up(&directive.status))
        .filter(|directive| is_follow_up_instruction(&directive.instruction))
        .filter(|directive| {
            if let Some(related_work_id) = related.as_deref() {
                return extract_related_work_id_from_instruction(&directive.instruction).as_deref()
                    == Some(related_work_id);
            }
            true
        })
        .find(|directive| {
            let existing_title = build_task_title_from_instruction(&directive.instruction);
            follow_up_titles_are_similar(&existing_title, candidate_title)
                && follow_up_bodies_are_similar(&directive.instruction, candidate_instruction)
        })
        .map(|directive| directive.directive_id.clone())
}

fn is_policy_repetition_follow_up_instruction(instruction: &str) -> bool {
    if !is_follow_up_instruction(instruction) {
        return false;
    }

    let validation_source = code_change_validation_source_text(instruction);
    let normalized = validation_source.trim().to_lowercase();
    if normalized.is_empty() {
        return false;
    }

    let stripped = strip_policy_only_hints(&normalized);
    let has_actionable_scope = contains_any_hint(&stripped, &CODE_CHANGE_ACTIONABLE_SCOPE_HINTS)
        && contains_any_hint(&stripped, &CODE_CHANGE_ACTION_HINTS)
        && contains_any_hint(&stripped, &CODE_CHANGE_STRONG_SCOPE_HINTS);

    contains_policy_only_hint(&normalized) && !has_actionable_scope
}

fn contains_any_hint(normalized: &str, hints: &[&str]) -> bool {
    hints.iter().any(|hint| normalized.contains(hint))
}

#[derive(Debug, Clone)]
struct AlnumTokenSpan {
    token: String,
    start: usize,
    end: usize,
}

fn tokenize_alnum_with_spans(value: &str) -> Vec<AlnumTokenSpan> {
    let chars = value.chars().collect::<Vec<_>>();
    let mut tokens = Vec::new();
    let mut index = 0usize;

    while index < chars.len() {
        if chars[index].is_alphanumeric() {
            let start = index;
            while index < chars.len() && chars[index].is_alphanumeric() {
                index += 1;
            }
            let token = chars[start..index].iter().collect::<String>();
            if !token.is_empty() {
                tokens.push(AlnumTokenSpan {
                    token,
                    start,
                    end: index,
                });
            }
            continue;
        }
        index += 1;
    }

    tokens
}

fn tokenize_alnum(value: &str) -> Vec<String> {
    tokenize_alnum_with_spans(value)
        .into_iter()
        .map(|span| span.token)
        .collect()
}

fn compact_alnum_chars(value: &str) -> Vec<char> {
    value.chars().filter(|ch| ch.is_alphanumeric()).collect()
}

fn compact_alnum_chars_with_indices(value: &str) -> (Vec<char>, Vec<usize>) {
    let chars = value.chars().collect::<Vec<_>>();
    let mut compact_chars = Vec::new();
    let mut compact_indices = Vec::new();

    for (index, ch) in chars.into_iter().enumerate() {
        if ch.is_alphanumeric() {
            compact_chars.push(ch);
            compact_indices.push(index);
        }
    }

    (compact_chars, compact_indices)
}

fn contains_compact_hint(normalized: &str, hints: &[&str]) -> bool {
    let compact_normalized = compact_alnum_chars(normalized);
    if compact_normalized.is_empty() {
        return false;
    }

    hints.iter().any(|hint| {
        let compact_hint = compact_alnum_chars(&hint.to_lowercase());
        if compact_hint.is_empty() || compact_hint.len() > compact_normalized.len() {
            return false;
        }

        compact_normalized
            .windows(compact_hint.len())
            .any(|window| window == compact_hint.as_slice())
    })
}

fn policy_token_matches(token: &str, hint_token: &str) -> bool {
    token == hint_token || token.starts_with(hint_token)
}

fn contains_policy_only_hint(normalized: &str) -> bool {
    if contains_any_hint(normalized, &CODE_CHANGE_POLICY_ONLY_HINTS)
        || contains_compact_hint(normalized, &CODE_CHANGE_POLICY_ONLY_HINTS)
    {
        return true;
    }

    let normalized_tokens = tokenize_alnum_with_spans(normalized);
    if normalized_tokens.is_empty() {
        return false;
    }

    CODE_CHANGE_POLICY_ONLY_HINTS.iter().any(|hint| {
        let hint_tokens = tokenize_alnum(&hint.to_lowercase());
        if hint_tokens.is_empty() || hint_tokens.len() > normalized_tokens.len() {
            return false;
        }

        normalized_tokens.windows(hint_tokens.len()).any(|window| {
            window
                .iter()
                .zip(hint_tokens.iter())
                .all(|(token, hint_token)| policy_token_matches(&token.token, hint_token))
        })
    })
}

fn strip_policy_only_hints(normalized: &str) -> String {
    let direct_replaced = CODE_CHANGE_POLICY_ONLY_HINTS
        .iter()
        .fold(normalized.to_string(), |acc, hint| acc.replace(hint, " "));

    let spans = tokenize_alnum_with_spans(&direct_replaced);
    if spans.is_empty() {
        return direct_replaced;
    }

    let mut sanitized_chars = direct_replaced.chars().collect::<Vec<_>>();
    for hint in CODE_CHANGE_POLICY_ONLY_HINTS {
        let hint_tokens = tokenize_alnum(&hint.to_lowercase());
        if hint_tokens.is_empty() || hint_tokens.len() > spans.len() {
            continue;
        }

        for window_start in 0..=spans.len() - hint_tokens.len() {
            let window = &spans[window_start..window_start + hint_tokens.len()];
            let matched = window
                .iter()
                .zip(hint_tokens.iter())
                .all(|(token, hint_token)| policy_token_matches(&token.token, hint_token));

            if !matched {
                continue;
            }

            let start = window.first().map(|token| token.start).unwrap_or(0);
            let end = window.last().map(|token| token.end).unwrap_or(start);
            for ch in sanitized_chars[start..end].iter_mut() {
                *ch = ' ';
            }
        }
    }

    let (compact_chars, compact_index_map) = compact_alnum_chars_with_indices(&direct_replaced);
    if !compact_chars.is_empty() {
        for hint in CODE_CHANGE_POLICY_ONLY_HINTS {
            let compact_hint = compact_alnum_chars(&hint.to_lowercase());
            if compact_hint.is_empty() || compact_hint.len() > compact_chars.len() {
                continue;
            }

            for window_start in 0..=compact_chars.len() - compact_hint.len() {
                let window_end = window_start + compact_hint.len();
                if &compact_chars[window_start..window_end] != compact_hint.as_slice() {
                    continue;
                }

                let start = compact_index_map[window_start];
                let end = compact_index_map[window_end - 1] + 1;
                for ch in sanitized_chars[start..end].iter_mut() {
                    *ch = ' ';
                }
            }
        }
    }

    sanitized_chars.into_iter().collect()
}

fn parse_code_change_field_line(line: &str) -> Option<(String, String)> {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return None;
    }

    let mut stripped = trimmed;
    loop {
        let normalized = strip_markdown_checkbox_prefix(strip_ordered_list_prefix(
            strip_unordered_list_prefix(stripped),
        ));
        if normalized == stripped {
            break;
        }
        stripped = normalized;
    }
    if stripped.is_empty() {
        return None;
    }

    for delimiter in ['=', ':', '：'] {
        let Some(index) = stripped.find(delimiter) else {
            continue;
        };
        let key = stripped[..index].trim().to_lowercase();
        if !matches!(key.as_str(), "instruction" | "title" | "scope") {
            continue;
        }

        let value = stripped[index + delimiter.len_utf8()..].trim();
        if value.is_empty() {
            continue;
        }
        return Some((key, value.to_string()));
    }

    None
}

fn strip_unordered_list_prefix(value: &str) -> &str {
    value
        .trim_start()
        .trim_start_matches(|ch: char| ch == '-' || ch == '*' || ch == '+' || ch == '•')
        .trim_start()
}

fn strip_ordered_list_prefix(value: &str) -> &str {
    let trimmed = value.trim_start();
    if trimmed.is_empty() {
        return trimmed;
    }

    let bytes = trimmed.as_bytes();
    let mut cursor = 0usize;
    let parenthesized = if bytes.first() == Some(&b'(') {
        cursor += 1;
        true
    } else {
        false
    };

    let digits_start = cursor;
    while cursor < bytes.len() && bytes[cursor].is_ascii_digit() {
        cursor += 1;
    }
    if cursor == digits_start {
        return trimmed;
    }

    if parenthesized {
        if cursor >= bytes.len() || bytes[cursor] != b')' {
            return trimmed;
        }
        cursor += 1;
        if cursor < bytes.len() && bytes[cursor] == b'.' {
            cursor += 1;
        }
    } else if cursor >= bytes.len() || !matches!(bytes[cursor], b'.' | b')') {
        return trimmed;
    } else {
        cursor += 1;
    }

    trimmed[cursor..].trim_start()
}

fn strip_markdown_checkbox_prefix(value: &str) -> &str {
    let trimmed = value.trim_start();
    let Some(rest_after_open) = trimmed.strip_prefix('[') else {
        return trimmed;
    };
    let Some(close_index) = rest_after_open.find(']') else {
        return trimmed;
    };

    let marker = rest_after_open[..close_index].trim();
    let is_checkbox = marker.is_empty() || matches!(marker, "x" | "X" | "v" | "V" | "✓");
    if !is_checkbox {
        return trimmed;
    }

    rest_after_open[close_index + 1..].trim_start()
}

fn code_change_validation_source_text(instruction: &str) -> String {
    let mut key_field_lines: Vec<String> = Vec::new();

    for line in instruction.lines() {
        let Some((_, value)) = parse_code_change_field_line(line) else {
            continue;
        };
        key_field_lines.push(value);
    }

    if key_field_lines.is_empty() {
        instruction.to_string()
    } else {
        key_field_lines.join("\n")
    }
}

fn validate_code_change_only_directive(instruction: &str) -> Result<(), ApplicationError> {
    let validation_source = code_change_validation_source_text(instruction);
    let normalized = validation_source.trim().to_lowercase();
    if normalized.is_empty() {
        return Err(ApplicationError::Validation(
            "instruction은 비어있지 않은 문자열이어야 합니다.".to_string(),
        ));
    }

    let normalized_without_policy_only_hints = strip_policy_only_hints(&normalized);
    let has_explicit_code_scope = contains_any_hint(
        &normalized_without_policy_only_hints,
        &CODE_CHANGE_SCOPE_HINTS,
    );
    let has_actionable_code_scope = contains_any_hint(
        &normalized_without_policy_only_hints,
        &CODE_CHANGE_ACTIONABLE_SCOPE_HINTS,
    );
    let has_strong_code_scope = contains_any_hint(
        &normalized_without_policy_only_hints,
        &CODE_CHANGE_STRONG_SCOPE_HINTS,
    );
    let has_code_context = has_explicit_code_scope
        || contains_any_hint(
            &normalized_without_policy_only_hints,
            &CODE_CHANGE_CONTEXT_HINTS,
        );
    let has_code_change_action = contains_any_hint(
        &normalized_without_policy_only_hints,
        &CODE_CHANGE_ACTION_HINTS,
    );
    let has_negated_code_change_action = contains_any_hint(
        &normalized_without_policy_only_hints,
        &CODE_CHANGE_NEGATION_HINTS,
    ) || contains_compact_hint(
        &normalized_without_policy_only_hints,
        &CODE_CHANGE_NEGATION_HINTS,
    );
    let has_policy_only_language = contains_policy_only_hint(&normalized);
    let has_artifact_focused_language = contains_any_hint(&normalized, &ARTIFACT_FOCUSED_HINTS);
    let has_artifact_only_override = contains_any_hint(&normalized, &ARTIFACT_ONLY_OVERRIDE_HINTS);
    let policy_only_without_concrete_code_scope = has_policy_only_language
        && (!has_actionable_code_scope || !has_code_change_action || !has_strong_code_scope);
    if policy_only_without_concrete_code_scope {
        return Err(ApplicationError::Validation(
            "이번 사이클부터 코드 변경형 작업만 허용됩니다. instruction에 코드 변경 범위(예: 파일/모듈 수정, 구현, 테스트)를 명시해 주세요."
                .to_string(),
        ));
    }
    if has_negated_code_change_action {
        return Err(ApplicationError::Validation(
            "이번 사이클부터 코드 변경형 작업만 허용됩니다. instruction에 코드 변경 범위(예: 파일/모듈 수정, 구현, 테스트)를 명시해 주세요."
                .to_string(),
        ));
    }
    // "코드 경로/키워드만 있고 실제 변경 동작이 없는" 읽기/조사형 지시를 차단한다.
    let has_code_change_intent =
        has_code_change_action && (has_explicit_code_scope || has_code_context);
    let artifact_focused_without_actionable_code_scope = has_artifact_focused_language
        && (has_artifact_only_override
            || !has_actionable_code_scope
            || !has_code_change_action
            || !has_strong_code_scope);

    if has_code_change_intent && !artifact_focused_without_actionable_code_scope {
        return Ok(());
    }

    Err(ApplicationError::Validation(
        "이번 사이클부터 코드 변경형 작업만 허용됩니다. instruction에 코드 변경 범위(예: 파일/모듈 수정, 구현, 테스트)를 명시해 주세요."
            .to_string(),
    ))
}

fn normalize_optional_string(value: Option<String>) -> Option<String> {
    value
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

fn normalize_optional_agent_reference(
    value: Option<String>,
    field: &str,
) -> Result<Option<String>, ApplicationError> {
    let Some(value) = value else {
        return Ok(None);
    };

    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }

    Ok(Some(normalize_agent_field(trimmed, field)?))
}

fn can_report_to(org_level: &str, parent_org_level: &str) -> bool {
    match org_level {
        "orchestrator" | "chief" => false,
        // Workers report directly to orchestrator
        "worker" | "lead" | "member" => {
            parent_org_level == "orchestrator" || parent_org_level == "chief"
        }
        _ => false,
    }
}

fn default_parent_for_org_level(
    agents: &[RuntimeUserAgent],
    agent_id: &str,
    org_level: &str,
) -> Option<String> {
    match org_level {
        // Workers report directly to orchestrator
        "worker" | "lead" | "member" => sorted_agent_refs(agents)
            .into_iter()
            .find(|agent| {
                (agent.org_level == "orchestrator" || agent.org_level == "chief")
                    && agent.id != agent_id
            })
            .map(|agent| agent.id.clone()),
        _ => None,
    }
}

fn validate_agent_topology(agents: &[RuntimeUserAgent]) -> Result<(), ApplicationError> {
    let by_id: HashMap<&str, &RuntimeUserAgent> = agents
        .iter()
        .map(|agent| (agent.id.as_str(), agent))
        .collect();

    for agent in agents {
        let is_orch = agent.org_level == "orchestrator" || agent.org_level == "chief";
        if is_orch && agent.reports_to.is_some() {
            return Err(ApplicationError::Validation(format!(
                "orchestrator 레벨 에이전트는 reportsTo를 가질 수 없습니다: {}",
                agent.display_name
            )));
        }
        if !is_orch && agent.reports_to.is_none() {
            return Err(ApplicationError::Validation(format!(
                "{}(orgLevel={})는 reportsTo가 필수입니다.",
                agent.display_name, agent.org_level
            )));
        }

        let Some(parent_id) = agent.reports_to.as_deref() else {
            continue;
        };
        if parent_id == agent.id {
            return Err(ApplicationError::Validation(format!(
                "자기 자신을 reportsTo로 지정할 수 없습니다: {}",
                agent.display_name
            )));
        }

        let Some(parent) = by_id.get(parent_id).copied() else {
            return Err(ApplicationError::Validation(format!(
                "reportsTo 대상 에이전트를 찾을 수 없습니다: {}",
                parent_id
            )));
        };

        if !can_report_to(agent.org_level.as_str(), parent.org_level.as_str()) {
            return Err(ApplicationError::Validation(format!(
                "{}(orgLevel={})는 {}(orgLevel={}) 아래에 배치할 수 없습니다.",
                agent.display_name, agent.org_level, parent.display_name, parent.org_level
            )));
        }
    }

    for agent in agents {
        let mut visited = HashSet::new();
        let mut cursor = Some(agent.id.as_str());
        while let Some(current_id) = cursor {
            if !visited.insert(current_id.to_string()) {
                return Err(ApplicationError::Validation(format!(
                    "보고 체인에 순환이 있습니다: {}",
                    agent.display_name
                )));
            }
            cursor = by_id
                .get(current_id)
                .and_then(|current| current.reports_to.as_deref());
        }
    }

    Ok(())
}

fn normalize_message_channel(value: &str) -> Result<String, ApplicationError> {
    let normalized = value.trim().to_lowercase();
    if normalized.is_empty() {
        return Err(ApplicationError::Validation(
            "channel은 비어있지 않은 문자열이어야 합니다.".to_string(),
        ));
    }

    match normalized.as_str() {
        CHANNEL_PLAN | CHANNEL_WORK | CHANNEL_REVIEW | CHANNEL_RISK => Ok(normalized),
        _ => Err(ApplicationError::Validation(format!(
            "지원하지 않는 channel입니다: {}",
            value
        ))),
    }
}

fn normalize_required_risk_level(value: &str) -> Result<String, ApplicationError> {
    let normalized = value.trim().to_lowercase();
    if normalized.is_empty() {
        return Err(ApplicationError::Validation(
            "riskLevel은 비어있지 않은 문자열이어야 합니다.".to_string(),
        ));
    }

    match normalized.as_str() {
        RISK_LEVEL_LOW | RISK_LEVEL_HIGH => Ok(normalized),
        _ => Err(ApplicationError::Validation(format!(
            "지원하지 않는 riskLevel입니다: {} (지원: {}|{})",
            value, RISK_LEVEL_LOW, RISK_LEVEL_HIGH
        ))),
    }
}

fn normalize_due_by(value: &str) -> Result<String, ApplicationError> {
    let normalized = normalize_agent_field(value, "dueBy")?;
    let parsed = chrono::DateTime::parse_from_rfc3339(&normalized).map_err(|_| {
        ApplicationError::Validation("dueBy는 RFC3339 UTC 형식이어야 합니다.".to_string())
    })?;

    Ok(parsed.with_timezone(&Utc).to_rfc3339())
}

fn normalize_optional_note(value: Option<String>) -> Result<Option<String>, ApplicationError> {
    let Some(value) = value else {
        return Ok(None);
    };

    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.chars().count() > 500 {
        return Err(ApplicationError::Validation(
            "note는 최대 500자까지 허용됩니다.".to_string(),
        ));
    }

    Ok(Some(trimmed.to_string()))
}

fn normalize_org_level(value: &str) -> Result<String, ApplicationError> {
    let normalized = value.trim().to_lowercase();
    if normalized.is_empty() {
        return Err(ApplicationError::Validation(
            "orgLevel은 비어있지 않은 문자열이어야 합니다.".to_string(),
        ));
    }

    match normalized.as_str() {
        "orchestrator" | "worker" => Ok(normalized),
        // Legacy compat: map old names
        "chief" => Ok("orchestrator".to_string()),
        "lead" | "member" => Ok("worker".to_string()),
        _ => Err(ApplicationError::Validation(format!(
            "지원하지 않는 orgLevel입니다: {}",
            value
        ))),
    }
}

fn normalize_agent_type(value: &str) -> Result<String, ApplicationError> {
    let normalized = value.trim().to_lowercase();
    if normalized.is_empty() {
        return Err(ApplicationError::Validation(
            "type은 비어있지 않은 문자열이어야 합니다.".to_string(),
        ));
    }

    match normalized.as_str() {
        "codex" | "claude" | "gemini" => Ok(normalized),
        _ => Err(ApplicationError::Validation(format!(
            "지원하지 않는 agent type입니다: {}",
            value
        ))),
    }
}

fn resolve_provider_binary(agent: &str) -> Result<String, ApplicationError> {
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

fn build_provider_status_item(provider: &str, binary: &str) -> ProviderStatusItem {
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

fn resolve_cli_args(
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
fn build_claude_system_prompt() -> String {
    build_claude_system_prompt_dynamic(None, None, None)
}

/// Phase 27: 에이전트 정보와 과거 실패 패턴을 반영한 동적 system prompt 빌더.
///
/// - agent: RuntimeUserAgent 정보 (org_level, role_name, strengths, limitations)
/// - past_failures: 최근 실패 failure_kind 목록 (상위 3개)
/// - stage: 현재 실행 단계 (PLAN/WORK/REVIEW/COMPOUND)
fn build_claude_system_prompt_dynamic(
    agent: Option<&crate::application::ports::outbound::RuntimeUserAgent>,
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
                "development" => "\
[도메인 전문성: 개발(Development)]\n\
- 코드 품질: 린트, 포맷팅, 타입 안전성을 최우선으로 확인하세요.\n\
- 테스트: 변경사항에 대해 단위/통합 테스트를 반드시 작성하거나 업데이트하세요.\n\
- 아키텍처: 기존 코드베이스 패턴(모듈 구조, 네이밍 컨벤션, 에러 처리)을 따르세요.\n\
- 보안: OWASP Top 10 취약점(인젝션, XSS 등)에 주의하세요.\n\
- 성능: 불필요한 할당, N+1 쿼리, 블로킹 호출을 피하세요.",
                "marketing" => "\
[도메인 전문성: 마케팅(Marketing)]\n\
- 콘텐츠 전략: 타겟 오디언스, 채널별 톤앤매너, 핵심 메시지를 명확히 정의하세요.\n\
- SEO: 키워드 리서치, 메타 태그, 구조화된 데이터를 고려하세요.\n\
- 데이터 기반: A/B 테스트, 전환율, ROI 등 측정 가능한 지표를 제시하세요.\n\
- 브랜드 일관성: 브랜드 가이드라인과 톤앤매너를 일관되게 유지하세요.\n\
- 캠페인 관리: 일정, 예산, KPI를 구체적으로 수립하세요.",
                "business" => "\
[도메인 전문성: 사업(Business)]\n\
- 시장 분석: 경쟁사, 시장 규모, 트렌드를 데이터로 뒷받침하세요.\n\
- 재무 모델링: 수익 구조, 비용 분석, 손익분기점을 구체적으로 제시하세요.\n\
- 전략 프레임워크: SWOT, Porter's 5 Forces, BMC 등 적절한 프레임워크를 활용하세요.\n\
- 리스크 관리: 잠재 리스크와 대응 방안을 사전에 식별하세요.\n\
- 의사결정: 데이터와 근거에 기반한 명확한 액션 아이템을 도출하세요.",
                "data" => "\
[도메인 전문성: 데이터(Data)]\n\
- 데이터 품질: 입력 데이터의 유효성, 결측치, 이상치를 반드시 검증하세요.\n\
- 파이프라인 안정성: 멱등성, 재시도 로직, 에러 핸들링을 확보하세요.\n\
- 통계적 엄밀성: 표본 크기, 신뢰구간, 유의 수준을 명시하세요.\n\
- 시각화: 인사이트를 명확히 전달하는 차트와 대시보드를 제안하세요.\n\
- 개인정보: PII 마스킹, 접근 권한, 데이터 보존 정책을 준수하세요.",
                "content" => "\
[도메인 전문성: 콘텐츠(Content)]\n\
- 편집 품질: 맞춤법, 문법, 가독성을 꼼꼼히 검수하세요.\n\
- 일관성: 스타일 가이드, 용어집, 톤앤매너를 일관되게 적용하세요.\n\
- 오디언스 참여: 타겟 독자의 관심사와 니즈에 맞는 콘텐츠를 작성하세요.\n\
- 멀티미디어: 텍스트, 이미지, 영상 등 다양한 형식의 콘텐츠를 고려하세요.\n\
- SEO 최적화: 검색 엔진에 최적화된 제목, 메타 설명, 키워드를 포함하세요.",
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
        let is_chief = agent.map(|ag| ag.org_level == "orchestrator" || ag.org_level == "chief").unwrap_or(false);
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

fn provider_extra_args_from_settings<'a>(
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

fn append_provider_extra_args(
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

fn resolve_cli_timeout_ms(settings: &RuntimeExecutionSettings) -> u64 {
    settings.cli_timeout_ms.max(1_000)
}

fn resolve_stream_drain_timeout_ms() -> u64 {
    env::var("AGENT_COMPANY_STREAM_DRAIN_TIMEOUT_MS")
        .ok()
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|value| *value >= 100)
        .unwrap_or(5_000)
}

fn is_truthy_env_value(value: &str) -> bool {
    matches!(
        value.trim().to_lowercase().as_str(),
        "1" | "true" | "yes" | "on" | "enabled"
    )
}

fn is_runtime_auto_execute_enabled() -> bool {
    match env::var("AGENT_COMPANY_RUNTIME_AUTO_EXECUTE") {
        Ok(value) => is_truthy_env_value(&value),
        Err(_) => true,
    }
}

fn default_auto_execute_stage(stage: &str) -> bool {
    matches!(stage, "PLAN" | "WORK" | "REVIEW" | "COMPOUND" | "SOLO_EXECUTE")
}

fn is_stage_selected_by_env(stage: &str, raw_config: &str) -> bool {
    raw_config
        .split(',')
        .map(|token| token.trim().to_uppercase())
        .filter(|token| !token.is_empty())
        .any(|token| token == stage)
}

fn should_auto_execute_stage(stage: &str) -> bool {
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

fn resolve_work_member_parallel_limit(member_count: usize) -> usize {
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

fn is_work_scope_violation_guard_enabled() -> bool {
    env::var("AGENT_COMPANY_WORK_SCOPE_VIOLATION_GUARD")
        .ok()
        .map(|value| is_truthy_env_value(&value))
        .unwrap_or(false)
}

fn is_work_target_coverage_guard_enabled() -> bool {
    env::var("AGENT_COMPANY_WORK_TARGET_COVERAGE_GUARD")
        .ok()
        .map(|value| is_truthy_env_value(&value))
        .unwrap_or(false)
}

async fn read_git_changed_paths(workdir: &Path) -> Option<HashSet<String>> {
    auto_stage_executor::read_git_changed_paths(workdir).await
}

async fn prepare_runtime_worktree(
    workdir: &Path,
    base_branch: &str,
    work_id: &str,
) -> Result<auto_stage_executor::RuntimeWorktreeSession, String> {
    auto_stage_executor::prepare_runtime_worktree(workdir, base_branch, work_id).await
}

async fn cleanup_runtime_worktree(
    workdir: &Path,
    session: &auto_stage_executor::RuntimeWorktreeSession,
) -> Result<(), String> {
    auto_stage_executor::cleanup_runtime_worktree(workdir, session).await
}

async fn finalize_runtime_worktree_merge(
    workdir: &Path,
    session: &auto_stage_executor::RuntimeWorktreeSession,
    work_id: &str,
) -> Result<String, String> {
    auto_stage_executor::finalize_runtime_worktree_merge(workdir, session, work_id).await
}

async fn recover_runtime_worktree_session(
    workdir: &Path,
    base_branch: &str,
    work_id: &str,
) -> Result<Option<auto_stage_executor::RuntimeWorktreeSession>, String> {
    auto_stage_executor::recover_runtime_worktree_session(workdir, base_branch, work_id).await
}

async fn checkpoint_runtime_worktree_commit(
    worktree_path: &Path,
    message: &str,
) -> Result<Option<String>, String> {
    auto_stage_executor::checkpoint_runtime_worktree_commit(worktree_path, message).await
}

async fn merge_runtime_branch_into_worktree(
    target_worktree_path: &Path,
    source_branch: &str,
) -> Result<String, String> {
    auto_stage_executor::merge_runtime_branch_into_worktree(target_worktree_path, source_branch)
        .await
}

async fn list_runtime_worktrees(
    workdir: &Path,
) -> Result<Vec<auto_stage_executor::RuntimeWorktreeInfo>, String> {
    auto_stage_executor::list_runtime_worktrees(workdir).await
}

async fn remove_runtime_worktree_by_key(workdir: &Path, key: &str) -> Result<String, String> {
    auto_stage_executor::remove_runtime_worktree_by_key(workdir, key).await
}

async fn read_git_changed_path_fingerprints(
    workdir: &Path,
    paths: &HashSet<String>,
) -> HashMap<String, u64> {
    auto_stage_executor::read_git_changed_path_fingerprints(workdir, paths).await
}

async fn read_git_head_commit(workdir: &Path) -> Option<String> {
    auto_stage_executor::read_git_head_commit(workdir).await
}

async fn read_work_output_artifact_fingerprints(
    workdir: &Path,
    work_id: &str,
) -> HashMap<String, u64> {
    auto_stage_executor::read_work_output_artifact_fingerprints(workdir, work_id).await
}

fn classify_changed_paths_by_fingerprints(
    before: &HashMap<String, u64>,
    after: &HashMap<String, u64>,
) -> Vec<String> {
    auto_stage_executor::classify_changed_paths_by_fingerprints(before, after)
}

async fn classify_new_work_changes_with_fingerprints(
    workdir: &Path,
    before: &HashSet<String>,
    after: &HashSet<String>,
    before_fingerprints: &HashMap<String, u64>,
    work_id: &str,
) -> (Vec<String>, Vec<String>, Vec<String>) {
    auto_stage_executor::classify_new_work_changes_with_fingerprints(
        workdir,
        before,
        after,
        before_fingerprints,
        work_id,
    )
    .await
}

async fn classify_committed_work_changes(
    workdir: &Path,
    before_head: Option<&str>,
    after_head: Option<&str>,
    work_id: &str,
) -> (Vec<String>, Vec<String>, Vec<String>) {
    auto_stage_executor::classify_committed_work_changes(workdir, before_head, after_head, work_id)
        .await
}

fn summarize_paths(paths: &[String], max_items: usize) -> String {
    auto_stage_executor::summarize_paths(paths, max_items)
}

fn collect_forbidden_template_source_paths(paths: &[String]) -> Vec<String> {
    auto_stage_executor::collect_forbidden_template_source_paths(paths)
}

fn collect_out_of_scope_source_paths(
    source_paths: &[String],
    target_patterns: &[String],
) -> Vec<String> {
    auto_stage_executor::collect_out_of_scope_source_paths(source_paths, target_patterns)
}

fn compute_target_file_hit_ratio(target_patterns: &[String], source_paths: &[String]) -> f64 {
    auto_stage_executor::compute_target_file_hit_ratio(target_patterns, source_paths)
}

async fn run_work_verification_commands(
    push_tx: &broadcast::Sender<WsPushEvent>,
    workdir_string: &str,
    selected_agent: &RuntimeUserAgent,
    request_id: &str,
    execution_root: &Path,
    task: &WorkTask,
    timeout_ms: u64,
) -> Result<(), String> {
    auto_stage_executor::run_work_verification_commands(
        push_tx,
        workdir_string,
        selected_agent,
        request_id,
        execution_root,
        task,
        timeout_ms,
    )
    .await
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

    let structured_fields = parse_directive_structured_fields(&raw_instruction, &task_title);
    validate_required_structured_fields(&structured_fields)?;
    validate_code_change_only_directive(&raw_instruction)?;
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
    let routed_chiefs = resolve_directive_target_chiefs(&agents, &Vec::new(), &raw_instruction)?;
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
            instruction: raw_instruction.clone(),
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

/// work_id에 해당하는 모든 history 파일(plans/solutions/reviews)을 수집한다.
async fn collect_history_files_for_work(workdir: &Path, work_id: &str) -> Vec<(String, String)> {
    archive::collect_history_files_for_work(workdir, work_id).await
}

/// 마크다운 요약 파일에서 제목을 추출한다.
/// YAML 프론트매터 title 필드 → 첫 번째 H1 → work_id 순으로 폴백한다.
fn extract_summary_title(content: &str, work_id: &str) -> String {
    archive::extract_summary_title(content, work_id)
}

/// ANTHROPIC_API_KEY 가 없을 때 사용하는 템플릿 기반 요약본을 생성한다.
fn build_template_summary(
    work_id: &str,
    task_title: &str,
    history_files: &[(String, String)],
) -> String {
    archive::build_template_summary(work_id, task_title, history_files)
}

/// Claude API (claude-haiku-4-5)를 이용해 사이클 요약을 생성한다.
/// ANTHROPIC_API_KEY 환경변수가 필요하며 실패 시 Err를 반환한다.
async fn summarize_with_claude_api(
    api_key: &str,
    combined_content: &str,
    task_title: &str,
    work_id: &str,
) -> Result<String, String> {
    let client = reqwest::Client::new();

    let prompt = format!(
        "다음은 AI 에이전트 사이클(work_id: {work_id})의 PLAN · WORK · REVIEW 기록입니다.\n\
         태스크: {task_title}\n\n\
         ---\n{combined_content}\n---\n\n\
         위 기록을 CEO가 읽는 업무 보고서 형식으로 요약하세요.\n\
         독자는 개발자가 아닌 경영자이므로, 기술 용어를 최소화하고 비즈니스 관점에서 쉽게 작성하세요.\n\
         각 섹션은 2~4문장으로 제한하고 한국어로 작성하세요.\n\n\
         ## 한 줄 요약\n(이번 작업을 한 문장으로 표현. 핵심 성과를 담아 임팩트 있게)\n\n\
         ## 달성한 성과\n(구체적으로 무엇을 완성했는가. 수치나 결과물이 있으면 포함)\n\n\
         ## 비즈니스 의미\n(이 성과가 회사/프로젝트에 왜 중요한가. 어떤 가치를 만드는가)\n\n\
         ## 주요 결정 사항\n(진행 중 중요한 선택이 있었다면 무엇을 왜 선택했는가)\n\n\
         ## 어려웠던 점\n(주요 도전 과제와 어떻게 해결했는가. 없으면 '특이사항 없음')\n\n\
         ## 다음 권장 행동\n(이 작업을 기반으로 CEO가 다음에 지시하면 좋을 사항)"
    );

    let body = serde_json::json!({
        "model": "claude-haiku-4-5-20251001",
        "max_tokens": 1024,
        "messages": [{"role": "user", "content": prompt}]
    });

    let response = client
        .post("https://api.anthropic.com/v1/messages")
        .header("x-api-key", api_key)
        .header("anthropic-version", "2023-06-01")
        .header("content-type", "application/json")
        .json(&body)
        .timeout(std::time::Duration::from_secs(30))
        .send()
        .await
        .map_err(|e| format!("HTTP 오류: {e}"))?;

    if !response.status().is_success() {
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
        let preview = truncate_with_ellipsis(&text, 300);
        return Err(format!("API {status}: {preview}"));
    }

    let json: serde_json::Value = response
        .json()
        .await
        .map_err(|e| format!("응답 파싱 오류: {e}"))?;

    let text = json["content"][0]["text"]
        .as_str()
        .ok_or_else(|| "응답에 text 필드 없음".to_string())?
        .to_string();

    let now = Utc::now();
    let date = now.format("%Y-%m-%d").to_string();
    let quoted_title = serde_json::to_string(task_title).unwrap_or_else(|_| "\"\"".to_string());
    let markdown = format!(
        "---\ndate: \"{date}\"\nwork_id: \"{work_id}\"\ntitle: {title}\ntags:\n  - cycle-summary\n---\n\n\
         # Cycle Summary: {task_title}\n\n{text}\n",
        title = quoted_title,
    );

    Ok(markdown)
}

/// `claude -p "<prompt>"` CLI를 subprocess로 실행해 요약을 생성한다.
/// ANTHROPIC_API_KEY 없이 claude CLI 인증만으로 AI 요약이 가능하도록 한다.
async fn summarize_with_claude_cli(
    combined_content: &str,
    task_title: &str,
    work_id: &str,
) -> Result<String, String> {
    // claude 바이너리 탐색 (PATH 우선, 공통 설치 경로 폴백)
    let claude_bin = runtime_environment::find_binary_in_path("claude")
        .or_else(|| {
            let candidates = [
                PathBuf::from("/Users")
                    .join(std::env::var("USER").unwrap_or_default())
                    .join(".local/bin/claude"),
                PathBuf::from("/usr/local/bin/claude"),
                PathBuf::from("/opt/homebrew/bin/claude"),
            ];
            candidates
                .into_iter()
                .find(|p| runtime_environment::is_executable_file(p))
        })
        .ok_or_else(|| "claude CLI를 찾을 수 없습니다.".to_string())?;

    let prompt = format!(
        "다음은 AI 에이전트 사이클(work_id: {work_id})의 PLAN · WORK · REVIEW 기록입니다.\n\
         태스크: {task_title}\n\n\
         ---\n{combined_content}\n---\n\n\
         위 기록을 CEO가 읽는 업무 보고서 형식으로 한국어로 요약하세요.\n\
         독자는 개발자가 아닌 경영자이므로 기술 용어를 최소화하고 비즈니스 관점으로 작성하세요.\n\
         각 섹션은 2~4문장으로 제한하세요.\n\n\
         ## 한 줄 요약\n(이번 작업을 한 문장으로. 핵심 성과를 담아 임팩트 있게)\n\n\
         ## 달성한 성과\n(구체적으로 무엇을 완성했는가. 수치나 결과물 포함)\n\n\
         ## 비즈니스 의미\n(왜 중요한가. 어떤 가치를 만드는가)\n\n\
         ## 주요 결정 사항\n(중요한 기술적 선택과 이유)\n\n\
         ## 어려웠던 점\n(주요 도전과 해결 방법. 없으면 '특이사항 없음')\n\n\
         ## 다음 권장 행동\n(CEO가 다음에 지시하면 좋을 사항)"
    );

    let output = tokio::process::Command::new(&claude_bin)
        .args(["-p", "--dangerously-skip-permissions", &prompt])
        .output()
        .await
        .map_err(|e| format!("claude CLI 실행 실패: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "claude CLI 종료코드 {}: {}",
            output.status.code().unwrap_or(-1),
            truncate_with_ellipsis(stderr.trim(), 200)
        ));
    }

    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if text.is_empty() {
        return Err("claude CLI 출력이 비어있습니다.".to_string());
    }

    let now = Utc::now();
    let date = now.format("%Y-%m-%d").to_string();
    let quoted_title = serde_json::to_string(task_title).unwrap_or_else(|_| "\"\"".to_string());
    let markdown = format!(
        "---\ndate: \"{date}\"\nwork_id: \"{work_id}\"\ntitle: {title}\ntags:\n  - cycle-summary\n---\n\n\
         # Cycle Summary: {task_title}\n\n{text}\n",
        title = quoted_title,
    );

    Ok(markdown)
}

fn history_reindex_queue_store() -> &'static Mutex<HashMap<String, HistoryReindexQueueState>> {
    HISTORY_REINDEX_QUEUE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn rag_reindex_queue_store() -> &'static Mutex<RagReindexQueueState> {
    RAG_REINDEX_QUEUE.get_or_init(|| Mutex::new(RagReindexQueueState::default()))
}

fn rag_reindex_queue_key(workdir: &str, domain: Option<&str>) -> String {
    format!("{workdir}::{}", domain.unwrap_or("all"))
}

async fn dispatch_rag_reindex(args: RagReindexDispatchArgs) {
    let queue_key = rag_reindex_queue_key(&args.workdir_display, args.domain.as_deref());
    let (start_worker, pending_count) = {
        let mut queue = rag_reindex_queue_store().lock().await;
        let already_queued = queue.queued_jobs.contains_key(&queue_key);
        queue.queued_jobs.insert(queue_key.clone(), args.clone());
        if !already_queued {
            queue.queued_keys.push_back(queue_key);
        }
        let pending = queue.queued_keys.len();
        if queue.running {
            (false, pending)
        } else {
            queue.running = true;
            (true, pending)
        }
    };

    if !start_worker {
        let domain_label = args.domain.as_deref().unwrap_or("all");
        push_log_message(
            &args.push_tx,
            &args.workdir_display,
            "stdout",
            &format!("[rag-reindex] 큐 등록: domain={domain_label}, pending={pending_count}"),
        );
        return;
    }

    tokio::spawn(async move {
        loop {
            let next_job = {
                let mut queue = rag_reindex_queue_store().lock().await;
                match queue.queued_keys.pop_front() {
                    Some(key) => queue.queued_jobs.remove(&key),
                    None => {
                        queue.running = false;
                        None
                    }
                }
            };

            let Some(job) = next_job else {
                break;
            };

            run_rag_reindex_job(job).await;
        }
    });
}

async fn run_rag_reindex_job(args: RagReindexDispatchArgs) {
    let RagReindexDispatchArgs {
        rag_engine_root,
        uv_binary_arg,
        workdir,
        workdir_display,
        domain,
        push_tx,
    } = args;

    let rag_data_dir = workdir.join(".agentCompany").join("rag-engine-data");
    let rag_docs_root = workdir.join(".agentCompany").join("knowledge-base");
    if let Err(error) = fs::create_dir_all(&rag_data_dir).await {
        warn!(
            "rag reindex skipped (mkdir failed): workdir={}, error={}",
            workdir_display, error
        );
        return;
    }
    if !rag_docs_root.exists() {
        warn!(
            "rag reindex skipped (kb root missing): workdir={}, kbRoot={}",
            workdir_display,
            rag_docs_root.to_string_lossy()
        );
        return;
    }

    let project_arg = rag_engine_root.to_string_lossy().to_string();
    let cli_path = rag_engine_root.join("cli.py");
    let cli_arg = cli_path.to_string_lossy().to_string();
    let rag_data_arg = rag_data_dir.to_string_lossy().to_string();
    let rag_docs_arg = rag_docs_root.to_string_lossy().to_string();
    let domain_label = domain.as_deref().unwrap_or("all");
    let reindex_mode = resolve_rag_reindex_mode_runtime();
    let mode_label = reindex_mode.as_str();

    push_log_message(
        &push_tx,
        &workdir_display,
        "stdout",
        &format!("[rag-reindex] 시작: domain={domain_label}, mode={mode_label}"),
    );

    // .venv가 없으면 uv 의존성 설치 구간이므로 사용자에게 알린다.
    let needs_bootstrap = !rag_engine_root.join(".venv").exists();
    if needs_bootstrap {
        if reindex_mode.requires_local_extra() {
            push_log_message(
                &push_tx,
                &workdir_display,
                "stdout",
                "RAG 로컬 임베딩(sentence-transformers) 설치 중... 처음 실행 시 수분이 걸릴 수 있습니다.",
            );
        } else {
            push_log_message(
                &push_tx,
                &workdir_display,
                "stdout",
                "RAG 기본 의존성 설치 중... 잠시 후 sparse(BM25) 재인덱싱을 시작합니다.",
            );
        }
    }

    let mut command = Command::new(&uv_binary_arg);
    command.arg("run").arg("--project").arg(&project_arg);
    if reindex_mode.requires_local_extra() {
        command.arg("--extra").arg("local");
    }
    command
        .arg(&cli_arg)
        .arg("ingest")
        .arg("--mode")
        .arg(mode_label);
    if let Some(domain_name) = domain.as_ref() {
        command.arg("--domain").arg(domain_name);
    }

    let mut child = match command
        .env("RAG_ENGINE_DATA_DIR", &rag_data_arg)
        .env("RAG_ENGINE_KB_ROOT", &rag_docs_arg)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(child) => child,
        Err(error) => {
            warn!(
                "rag reindex failed (uv spawn): workdir={}, domain={}, error={}",
                workdir_display, domain_label, error
            );
            push_log_message(
                &push_tx,
                &workdir_display,
                "stderr",
                &format!("[rag-reindex] 실행 실패: {}", error),
            );
            if needs_bootstrap {
                if reindex_mode.requires_local_extra() {
                    push_log_message(
                        &push_tx,
                        &workdir_display,
                        "stderr",
                        "RAG 로컬 임베딩 설치 실패. GEMINI_API_KEY 또는 OPENAI_API_KEY를 설정하면 클라우드 임베딩을 사용할 수 있습니다.",
                    );
                } else {
                    push_log_message(
                        &push_tx,
                        &workdir_display,
                        "stderr",
                        "RAG 기본 의존성 설치 실패. uv 환경을 확인해 주세요.",
                    );
                }
            }
            return;
        }
    };

    let stdout_task = child.stdout.take().map(|stdout| {
        let push_tx = push_tx.clone();
        let workdir = workdir_display.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            loop {
                match lines.next_line().await {
                    Ok(Some(line)) => {
                        let trimmed = line.trim();
                        if trimmed.is_empty() || !should_emit_rag_progress_line(trimmed) {
                            continue;
                        }
                        push_log_message(
                            &push_tx,
                            &workdir,
                            "stdout",
                            &format!("[rag-reindex] {}", truncate_with_ellipsis(trimmed, 240)),
                        );
                    }
                    Ok(None) => break,
                    Err(error) => {
                        push_log_message(
                            &push_tx,
                            &workdir,
                            "stderr",
                            &format!("[rag-reindex] stdout 읽기 실패: {}", error),
                        );
                        break;
                    }
                }
            }
        })
    });

    let stderr_task = child.stderr.take().map(|stderr| {
        let push_tx = push_tx.clone();
        let workdir = workdir_display.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            let mut tail = Vec::<String>::new();

            loop {
                match lines.next_line().await {
                    Ok(Some(line)) => {
                        let trimmed = line.trim();
                        if trimmed.is_empty() {
                            continue;
                        }

                        if tail.len() >= 30 {
                            let _ = tail.remove(0);
                        }
                        tail.push(trimmed.to_string());

                        if !should_emit_rag_progress_line(trimmed) {
                            continue;
                        }
                        push_log_message(
                            &push_tx,
                            &workdir,
                            "stderr",
                            &format!("[rag-reindex] {}", truncate_with_ellipsis(trimmed, 240)),
                        );
                    }
                    Ok(None) => break,
                    Err(error) => {
                        push_log_message(
                            &push_tx,
                            &workdir,
                            "stderr",
                            &format!("[rag-reindex] stderr 읽기 실패: {}", error),
                        );
                        break;
                    }
                }
            }

            tail
        })
    });

    let status = match child.wait().await {
        Ok(value) => value,
        Err(error) => {
            warn!(
                "rag reindex failed (wait): workdir={}, domain={}, error={}",
                workdir_display, domain_label, error
            );
            push_log_message(
                &push_tx,
                &workdir_display,
                "stderr",
                &format!("[rag-reindex] 실행 대기 실패: {}", error),
            );
            if needs_bootstrap {
                if reindex_mode.requires_local_extra() {
                    push_log_message(
                        &push_tx,
                        &workdir_display,
                        "stderr",
                        "RAG 로컬 임베딩 설치 실패. GEMINI_API_KEY 또는 OPENAI_API_KEY를 설정하면 클라우드 임베딩을 사용할 수 있습니다.",
                    );
                } else {
                    push_log_message(
                        &push_tx,
                        &workdir_display,
                        "stderr",
                        "RAG 기본 의존성 설치 실패. uv 환경을 확인해 주세요.",
                    );
                }
            }
            return;
        }
    };

    if let Some(task) = stdout_task {
        let _ = task.await;
    }
    let stderr_tail = match stderr_task {
        Some(task) => task.await.unwrap_or_default(),
        None => vec![],
    };

    if status.success() {
        info!(
            "rag reindex completed: workdir={}, dataDir={}, kbRoot={}, domain={}, mode={}",
            workdir_display, rag_data_arg, rag_docs_arg, domain_label, mode_label
        );
        push_log_message(
            &push_tx,
            &workdir_display,
            "stdout",
            &format!("[rag-reindex] 완료: domain={domain_label}, mode={mode_label}"),
        );
        if needs_bootstrap {
            if reindex_mode.requires_local_extra() {
                push_log_message(
                    &push_tx,
                    &workdir_display,
                    "stdout",
                    "RAG 로컬 임베딩 설치 완료. RAG 검색이 활성화되었습니다.",
                );
            } else {
                push_log_message(
                    &push_tx,
                    &workdir_display,
                    "stdout",
                    "RAG 기본 의존성 설치 완료. sparse(BM25) 재인덱싱이 활성화되었습니다.",
                );
            }
        }
        return;
    }

    let status_detail = format_exit_status_detail(&status);
    let stderr_summary = stderr_tail
        .iter()
        .rev()
        .find(|line| !line.trim().is_empty())
        .map(|line| truncate_with_ellipsis(line, 240))
        .unwrap_or_else(|| status_detail.clone());
    warn!(
        "rag reindex failed: workdir={}, domain={}, mode={}, status={}, stderr={}",
        workdir_display, domain_label, mode_label, status, stderr_summary
    );
    push_log_message(
        &push_tx,
        &workdir_display,
        "stderr",
        &format!(
            "[rag-reindex] 실패: mode={}, status={}, detail={}",
            mode_label, status_detail, stderr_summary
        ),
    );
    if needs_bootstrap {
        if reindex_mode.requires_local_extra() {
            push_log_message(
                &push_tx,
                &workdir_display,
                "stderr",
                "RAG 로컬 임베딩 설치 실패. GEMINI_API_KEY 또는 OPENAI_API_KEY를 설정하면 클라우드 임베딩을 사용할 수 있습니다.",
            );
        } else {
            push_log_message(
                &push_tx,
                &workdir_display,
                "stderr",
                "RAG 기본 의존성 설치 실패. uv 환경을 확인해 주세요.",
            );
        }
    }
}

fn cycle_report_progress_store() -> &'static Mutex<HashMap<String, CycleReportProgress>> {
    CYCLE_REPORT_PROGRESS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn cycle_report_progress_key(workdir: &Path, work_id: &str) -> String {
    format!("{}::{}", runtime_workdir_key(workdir), work_id)
}

async fn set_cycle_report_progress(workdir: &Path, work_id: &str, phase: &str, message: &str) {
    let key = cycle_report_progress_key(workdir, work_id);
    let mut progress = cycle_report_progress_store().lock().await;
    progress.insert(
        key,
        CycleReportProgress {
            phase: phase.to_string(),
            message: message.to_string(),
            updated_at: Utc::now().to_rfc3339(),
        },
    );
}

async fn read_cycle_report_progress(workdir: &Path, work_id: &str) -> Option<CycleReportProgress> {
    let key = cycle_report_progress_key(workdir, work_id);
    let progress = cycle_report_progress_store().lock().await;
    progress.get(&key).cloned()
}

async fn clear_cycle_report_progress(workdir: &Path, work_id: &str) {
    let key = cycle_report_progress_key(workdir, work_id);
    let mut progress = cycle_report_progress_store().lock().await;
    progress.remove(&key);
}

/// Phase 50: REVIEW 달성도 점수 로드 헬퍼.
/// {workdir}/.agentCompany/work/{work_id}/review/{agent_id}/review-report.md 를 검색해
/// `parse_review_completion_pct()` 결과를 0-100% 정수로 반환한다.
async fn load_review_completion_pct(workdir: &std::path::Path, work_id: &str) -> Option<u32> {
    let review_base = workdir
        .join(".agentCompany")
        .join("work")
        .join(work_id)
        .join("review");

    let mut entries = fs::read_dir(&review_base).await.ok()?;
    while let Ok(Some(entry)) = entries.next_entry().await {
        if !entry.file_type().await.map(|t| t.is_dir()).unwrap_or(false) {
            continue;
        }
        let review_output_dir = entry.path();
        if let Some((achieved, total)) =
            auto_stage_executor::parse_review_completion_pct(&review_output_dir).await
        {
            if total > 0 {
                return Some((achieved * 100 / total) as u32);
            }
        }
    }
    None
}

#[derive(Clone)]
struct HistoryReindexDispatchArgs {
    rag_engine_root: Option<PathBuf>,
    workdir: PathBuf,
    company_dir: PathBuf,
    workdir_string: String,
    push_tx: broadcast::Sender<WsPushEvent>,
    logs: Arc<RwLock<LogBuffers>>,
    trigger: String,
}

async fn dispatch_history_reindex(args: HistoryReindexDispatchArgs) {
    let workdir_key = runtime_workdir_key(&args.workdir);
    {
        let mut queue = history_reindex_queue_store().lock().await;
        let entry = queue.entry(workdir_key.clone()).or_default();
        if entry.running {
            entry.queued = true;
            let queued_msg = format!(
                "[history-reindex] 실행 중인 작업에 재요청 큐잉: trigger={}",
                args.trigger
            );
            push_stdout(&args.logs, queued_msg.clone()).await;
            push_log_message(&args.push_tx, &args.workdir_string, "stdout", &queued_msg);
            return;
        }
        entry.running = true;
        entry.queued = false;
    }

    let history_reindex_args = args.clone();
    tokio::spawn(async move {
        let workdir_key = runtime_workdir_key(&history_reindex_args.workdir);
        let mut attempt = 0usize;
        loop {
            attempt += 1;
            let started_at = Instant::now();
            let start_msg = format!(
                "[history-reindex] 시작: trigger={}, attempt={}",
                history_reindex_args.trigger, attempt
            );
            push_stdout(&history_reindex_args.logs, start_msg.clone()).await;
            push_log_message(
                &history_reindex_args.push_tx,
                &history_reindex_args.workdir_string,
                "stdout",
                &start_msg,
            );

            match reindex_rag_history_domain(
                history_reindex_args.rag_engine_root.as_ref(),
                &history_reindex_args.workdir,
                &history_reindex_args.company_dir,
            )
            .await
            {
                Ok(summary) => {
                    let msg = format!(
                        "[history-reindex] 완료 ({}ms): {}",
                        started_at.elapsed().as_millis(),
                        summary
                    );
                    push_stdout(&history_reindex_args.logs, msg.clone()).await;
                    push_log_message(
                        &history_reindex_args.push_tx,
                        &history_reindex_args.workdir_string,
                        "stdout",
                        &msg,
                    );
                }
                Err(err) => {
                    let msg = format!(
                        "[history-reindex] 실패(비차단, {}ms): {}",
                        started_at.elapsed().as_millis(),
                        err
                    );
                    push_stderr(&history_reindex_args.logs, msg.clone()).await;
                    push_log_message(
                        &history_reindex_args.push_tx,
                        &history_reindex_args.workdir_string,
                        "stderr",
                        &msg,
                    );
                }
            }

            let rerun = {
                let mut queue = history_reindex_queue_store().lock().await;
                match queue.get_mut(&workdir_key) {
                    Some(entry) => {
                        if entry.queued {
                            entry.queued = false;
                            true
                        } else {
                            entry.running = false;
                            false
                        }
                    }
                    None => false,
                }
            };

            if rerun {
                let msg = "[history-reindex] 대기 중인 재요청 감지, 즉시 재실행".to_string();
                push_stdout(&history_reindex_args.logs, msg.clone()).await;
                push_log_message(
                    &history_reindex_args.push_tx,
                    &history_reindex_args.workdir_string,
                    "stdout",
                    &msg,
                );
                continue;
            }

            let mut queue = history_reindex_queue_store().lock().await;
            if queue
                .get(&workdir_key)
                .is_some_and(|entry| !entry.running && !entry.queued)
            {
                queue.remove(&workdir_key);
            }
            break;
        }
    });
}

struct CycleSummaryArgs {
    workdir: PathBuf,
    work_id: String,
    task_title: String,
    rag_engine_root: Option<PathBuf>,
    push_tx: broadcast::Sender<WsPushEvent>,
    workdir_string: String,
    logs: Arc<RwLock<LogBuffers>>,
    company_dir: PathBuf,
}

/// CYCLE_END 이후 백그라운드에서 호출되어 사이클 요약본을 생성·저장·RAG 재인덱스한다.
async fn generate_cycle_summary(args: CycleSummaryArgs) {
    let CycleSummaryArgs {
        workdir,
        work_id,
        task_title,
        rag_engine_root,
        push_tx,
        workdir_string,
        logs,
        company_dir,
    } = args;

    let msg = format!("[cycle-summary] {} 요약 생성 중...", work_id);
    push_log_message(&push_tx, &workdir_string, "stdout", &msg);
    set_cycle_report_progress(
        &workdir,
        &work_id,
        "collecting-history",
        "히스토리 기록을 수집하는 중입니다.",
    )
    .await;

    // 1. 해당 work_id의 history 파일 수집
    let history_files = collect_history_files_for_work(&workdir, &work_id).await;
    if history_files.is_empty() {
        set_cycle_report_progress(
            &workdir,
            &work_id,
            "failed",
            "히스토리 기록이 없어 보고서를 생성할 수 없습니다.",
        )
        .await;
        push_log_message(
            &push_tx,
            &workdir_string,
            "stderr",
            &format!("[cycle-summary] {} history 파일 없음, 요약 건너뜀", work_id),
        );
        return;
    }

    // 2. 내용 합치기 (API 입력 크기 제한)
    const MAX_COMBINED_CHARS: usize = 8_000;
    const MAX_PER_FILE_CHARS: usize = 3_000;
    let mut combined = String::new();
    for (name, content) in &history_files {
        // UTF-8 멀티바이트 경계를 깨지 않도록 문자 단위로 잘라 panic을 방지한다.
        let excerpt = truncate_with_ellipsis(content, MAX_PER_FILE_CHARS);
        combined.push_str(&format!("## {name}\n\n{excerpt}\n\n---\n\n"));
        if combined.len() >= MAX_COMBINED_CHARS {
            break;
        }
    }

    // 3. 요약 생성: ANTHROPIC_API_KEY → claude CLI → 템플릿 순으로 시도한다.
    set_cycle_report_progress(
        &workdir,
        &work_id,
        "generating-summary",
        "보고서 본문을 생성하는 중입니다.",
    )
    .await;
    let summary_content = 'summary: {
        // 3-a. ANTHROPIC_API_KEY 직접 호출
        if let Ok(api_key) = std::env::var("ANTHROPIC_API_KEY")
            && !api_key.trim().is_empty()
        {
            match summarize_with_claude_api(&api_key, &combined, &task_title, &work_id).await {
                Ok(content) => {
                    push_log_message(
                        &push_tx,
                        &workdir_string,
                        "stdout",
                        &format!("[cycle-summary] Claude API 요약 완료: {}", work_id),
                    );
                    break 'summary content;
                }
                Err(err) => {
                    push_log_message(
                        &push_tx,
                        &workdir_string,
                        "stderr",
                        &format!("[cycle-summary] Claude API 실패, CLI 시도: {}", err),
                    );
                }
            }
        }

        // 3-b. claude CLI (API 키 없어도 CLI 인증으로 동작)
        match summarize_with_claude_cli(&combined, &task_title, &work_id).await {
            Ok(content) => {
                push_log_message(
                    &push_tx,
                    &workdir_string,
                    "stdout",
                    &format!("[cycle-summary] Claude CLI 요약 완료: {}", work_id),
                );
                break 'summary content;
            }
            Err(err) => {
                push_log_message(
                    &push_tx,
                    &workdir_string,
                    "stderr",
                    &format!("[cycle-summary] Claude CLI 실패, 템플릿 사용: {}", err),
                );
            }
        }

        // 3-c. 템플릿 폴백
        build_template_summary(&work_id, &task_title, &history_files)
    };

    // 4. summaries/ 에 저장
    let summaries_dir = workdir
        .join(".agentCompany")
        .join("knowledge-base")
        .join("history")
        .join("summaries");

    set_cycle_report_progress(
        &workdir,
        &work_id,
        "saving-summary",
        "보고서를 저장하는 중입니다.",
    )
    .await;
    if let Err(err) = fs::create_dir_all(&summaries_dir).await {
        set_cycle_report_progress(
            &workdir,
            &work_id,
            "failed",
            "보고서 저장 디렉터리 생성에 실패했습니다.",
        )
        .await;
        push_log_message(
            &push_tx,
            &workdir_string,
            "stderr",
            &format!("[cycle-summary] 디렉터리 생성 실패: {}", err),
        );
        return;
    }

    let timestamp_slug = Utc::now().format("%Y%m%d-%H%M%S%3f").to_string();
    let file_name = format!("{}-{}-summary.md", timestamp_slug, work_id);
    let summary_path = summaries_dir.join(&file_name);

    if let Err(err) = fs::write(&summary_path, &summary_content).await {
        set_cycle_report_progress(&workdir, &work_id, "failed", "보고서 저장에 실패했습니다.")
            .await;
        push_log_message(
            &push_tx,
            &workdir_string,
            "stderr",
            &format!("[cycle-summary] 저장 실패: {}", err),
        );
        return;
    }

    let saved_msg = format!(
        "[cycle-summary] 저장 완료: .agentCompany/knowledge-base/history/summaries/{}",
        file_name
    );
    push_stdout(&logs, saved_msg.clone()).await;
    push_log_message(&push_tx, &workdir_string, "stdout", &saved_msg);
    set_cycle_report_progress(&workdir, &work_id, "completed", "보고서가 생성되었습니다.").await;

    // 5. history RAG 재인덱싱은 백그라운드 큐로 넘긴다 (보고서 노출을 블로킹하지 않음).
    let reindex_queued = "[cycle-summary] history RAG 재인덱싱을 백그라운드 큐에 등록했습니다.";
    push_stdout(&logs, reindex_queued.to_string()).await;
    push_log_message(&push_tx, &workdir_string, "stdout", reindex_queued);
    dispatch_history_reindex(HistoryReindexDispatchArgs {
        rag_engine_root,
        workdir,
        company_dir,
        workdir_string,
        push_tx,
        logs,
        trigger: format!("cycle-summary:{work_id}"),
    })
    .await;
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
                let pre = val.get("confidenceScore").and_then(|v| v.as_u64()).map(|v| v as u32);
                let areas: Vec<String> = val
                    .get("uncertaintyAreas")
                    .and_then(|v| v.as_array())
                    .map(|arr| arr.iter().filter_map(|v| v.as_str().map(String::from)).collect())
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
        file_accuracy.map(|acc| (acc * 100.0).round().min(100.0) as u32).unwrap_or(70)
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
                                "run", "--project", &project_arg,
                                "-m", "learning_engine.evo.inference",
                                "evolve", "--workdir", &evo_workdir,
                            ])
                            .stdout(std::process::Stdio::piped())
                            .stderr(std::process::Stdio::piped())
                            .output()
                            .await;

                        if let Ok(out) = output {
                            let stdout = String::from_utf8_lossy(&out.stdout);
                            let msg = if out.status.success() {
                                format!("Prompt evolution complete: {}", stdout.trim().chars().take(200).collect::<String>())
                            } else {
                                "Prompt evolution skipped (no population or insufficient data)".to_string()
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
                                "run", "--project", &project_arg,
                                "-m", "learning_engine.meta.inference",
                                "analyze", "--workdir", &meta_workdir,
                            ])
                            .stdout(std::process::Stdio::piped())
                            .stderr(std::process::Stdio::piped())
                            .output()
                            .await;

                        if let Ok(out) = output {
                            if out.status.success() {
                                let stdout = String::from_utf8_lossy(&out.stdout);
                                if let Ok(val) = serde_json::from_str::<serde_json::Value>(stdout.trim()) {
                                    let bn_count = val["bottleneck_count"].as_u64().unwrap_or(0);
                                    let dir_count = val["directive_count"].as_u64().unwrap_or(0);
                                    if bn_count > 0 {
                                        push_log_message(
                                            &meta_push_tx, &meta_workdir, "system",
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

fn normalize_workdir(raw: &str) -> Result<PathBuf, ApplicationError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(ApplicationError::Validation(
            "workdir는 비어있지 않은 문자열이어야 합니다.".to_string(),
        ));
    }

    let parsed = PathBuf::from(trimmed);
    if parsed.is_absolute() {
        return Ok(parsed);
    }

    let current_dir = std::env::current_dir().map_err(|error| {
        ApplicationError::Runtime(format!("현재 디렉토리 확인 실패: {}", error))
    })?;

    Ok(current_dir.join(parsed))
}

fn normalize_runtime_execution_settings(
    mut settings: RuntimeExecutionSettings,
) -> RuntimeExecutionSettings {
    settings.cli_timeout_ms = settings.cli_timeout_ms.max(1_000);
    settings.base_branch = {
        let normalized = settings.base_branch.trim();
        if normalized.is_empty() {
            "main".to_string()
        } else {
            normalized.to_string()
        }
    };
    settings.codex_extra_args = settings.codex_extra_args.trim().to_string();
    settings.claude_extra_args = settings.claude_extra_args.trim().to_string();
    settings.gemini_extra_args = settings.gemini_extra_args.trim().to_string();
    settings
}

fn merge_runtime_execution_settings(
    current: RuntimeExecutionSettings,
    patch: Option<RuntimeExecutionSettingsRequest>,
) -> RuntimeExecutionSettings {
    let Some(patch) = patch else {
        return current;
    };

    let mut next = current;
    if let Some(value) = patch.cli_timeout_ms {
        next.cli_timeout_ms = value;
    }
    if let Some(value) = patch.base_branch {
        next.base_branch = value;
    }
    if let Some(value) = patch.directive_auto_approve {
        next.directive_auto_approve = value;
    }
    if let Some(value) = patch.codex_extra_args {
        next.codex_extra_args = value;
    }
    if let Some(value) = patch.claude_extra_args {
        next.claude_extra_args = value;
    }
    if let Some(value) = patch.gemini_extra_args {
        next.gemini_extra_args = value;
    }
    if let Some(value) = patch.reasoning_provider {
        next.reasoning_provider = Some(value).filter(|v| !v.trim().is_empty());
    }
    if let Some(value) = patch.reasoning_model {
        next.reasoning_model = Some(value).filter(|v| !v.trim().is_empty());
    }
    if let Some(value) = patch.reasoning_thinking_budget {
        next.reasoning_thinking_budget = Some(value);
    }

    normalize_runtime_execution_settings(next)
}

fn to_runtime_execution_settings_response(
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

fn normalize_runtime_user_settings(settings: RuntimeUserSettings) -> RuntimeUserSettings {
    let mut seen = HashSet::new();
    let mut workdirs = Vec::new();

    settings.workdirs.into_iter().for_each(|value| {
        let trimmed = value.trim();
        if trimmed.is_empty() || seen.contains(trimmed) {
            return;
        }

        let normalized = trimmed.to_string();
        seen.insert(normalized.clone());
        workdirs.push(normalized);
    });

    let workdir = settings.workdir.and_then(|value| {
        let trimmed = value.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    });

    if let Some(active) = workdir.as_ref()
        && !seen.contains(active)
    {
        workdirs.insert(0, active.clone());
    }

    let execution = normalize_runtime_execution_settings(settings.execution);

    RuntimeUserSettings {
        workdir,
        workdirs,
        execution,
    }
}

fn runtime_workdir_key(workdir: &Path) -> String {
    workdir.to_string_lossy().to_string()
}

/// Standalone helper: check if auto-compose is needed after project analysis,
/// and if so, persist the new team to agents.json and broadcast the change.
async fn run_auto_compose_if_needed(
    workdir: &Path,
    ctx: &project_analyzer::ProjectContext,
    repository: &dyn RuntimeRepository,
    push_tx: &broadcast::Sender<WsPushEvent>,
) {
    let workdir_key = runtime_workdir_key(workdir);

    // Read current agents for this workdir
    let current_agents = match repository.read_user_agents().await {
        Ok(settings) => settings
            .workdirs
            .get(&workdir_key)
            .cloned()
            .unwrap_or_default(),
        Err(e) => {
            warn!("auto-compose: cannot read agents: {e}");
            return;
        }
    };

    let new_agents = match team_templates::maybe_auto_compose(workdir, ctx, &current_agents).await
    {
        Some(agents) => agents,
        None => return, // composition not needed
    };

    // Persist
    let mut settings = match repository.read_user_agents().await {
        Ok(s) => s,
        Err(e) => {
            warn!("auto-compose: cannot read agents for persist: {e}");
            return;
        }
    };

    let bucket = settings
        .workdirs
        .entry(workdir_key.clone())
        .or_default();
    bucket.clear();
    let created_count = new_agents.len();
    bucket.extend(new_agents);

    if let Err(e) = validate_agent_topology(bucket) {
        warn!("auto-compose: topology validation failed: {e}");
        return;
    }

    let all_agents = bucket.clone();
    if let Err(e) = repository.write_user_agents(&settings).await {
        warn!("auto-compose: failed to write agents: {e}");
        return;
    }

    // Sync KB docs
    let paths = repository.resolve_paths(workdir.to_path_buf());
    for agent in &all_agents {
        let _ = sync_agent_knowledge_docs(&paths, agent).await;
    }

    // Broadcast org chart update via a log event
    let envelope = build_envelope(
        "runtime:auto_compose",
        serde_json::json!({
            "workdir": workdir_key,
            "agents_created": created_count,
        }),
    );
    if let Ok(payload) = serde_json::to_value(envelope) {
        let _ = push_tx.send(WsPushEvent {
            workdir: Some(workdir_key.clone()),
            payload,
        });
    }

    info!(
        "auto-compose deployed {} agents for workdir={}",
        created_count, workdir_key,
    );
}

fn empty_runtime_snapshot() -> RuntimeSnapshot {
    RuntimeSnapshot {
        workdir: None,
        initialized: false,
        is_running: false,
        runtime_state: None,
        live_state: None,
        events: vec![],
        stdout: vec![],
        stderr: vec![],
        tasks: vec![],
    }
}

struct RuntimeLoopArgs {
    repository: Arc<dyn RuntimeRepository>,
    llm: Arc<dyn LlmPort>,
    push_tx: broadcast::Sender<WsPushEvent>,
    execution_state: Arc<Mutex<RuntimeExecutionState>>,
    paths: RuntimePaths,
    workdir: PathBuf,
    logs: Arc<RwLock<LogBuffers>>,
    config: RuntimeConfig,
    guideline_content: String,
    tasks: Vec<WorkTask>,
    stop_rx: oneshot::Receiver<String>,
    loop_wakeup: Arc<Notify>,
}

async fn run_runtime_loop(args: RuntimeLoopArgs) {
    let mut tasks = args.tasks;

    let mut runtime_state = RuntimeStateFile {
        status: "running".to_string(),
        updated_at: Utc::now().to_rfc3339(),
        active_workdir: args.workdir.to_string_lossy().to_string(),
        started_at: Some(Utc::now().to_rfc3339()),
        guideline_path: Some(
            runtime_guideline_path_for_paths(&args.paths)
                .to_string_lossy()
                .to_string(),
        ),
        processed_events: Some(0),
        pid: Some(std::process::id()),
        stage_message_generation_enabled: Some(args.llm.is_enabled()),
        stage_message_model: Some(args.llm.model_name()),
        role_prompt_version: Some(ROLE_PROMPT_VERSION.to_string()),
        stopped_at: None,
        reason: None,
    };

    let mut task_index = 0usize;
    let mut stage_index = 0usize;
    let mut recent_events: Vec<RuntimeEvent> = Vec::new();
    let mut last_blocked_transition: Option<String> = None;
    let mut last_policy_hash: Option<String> = None;
    let mut policy_reapproval_work_id: Option<String> = None;
    let mut rag_context_cache = HashMap::<String, String>::new();
    let mut pending_worktree_sessions =
        HashMap::<String, auto_stage_executor::RuntimeWorktreeSession>::new();
    let mut stop_rx = args.stop_rx;
    // 프로젝트 컨텍스트 주기 분석: 루프 시작 시 즉시 분석된 것으로 간주 (init 시 이미 실행됨)
    let mut last_project_context_at = std::time::Instant::now();

    push_stdout(
        &args.logs,
        format!(
            "[agent-company] workdir: {}",
            args.workdir.to_string_lossy()
        ),
    )
    .await;
    push_stdout(
        &args.logs,
        format!(
            "[agent-company] guideline: {}",
            runtime_guideline_path_for_paths(&args.paths).to_string_lossy()
        ),
    )
    .await;
    push_stdout(
        &args.logs,
        format!(
            "[agent-company] mode: {}",
            if STAGES.iter().any(|stage| should_auto_execute_stage(stage)) {
                if args.llm.is_enabled() {
                    format!("llm:{}+auto-cli", args.llm.model_name())
                } else {
                    "auto-cli".to_string()
                }
            } else if args.llm.is_enabled() {
                format!("llm:{}", args.llm.model_name())
            } else {
                "simulation".to_string()
            }
        ),
    )
    .await;
    push_stdout(
        &args.logs,
        "[agent-company] 실시간 에이전트 루프 시작 (종료: Ctrl+C)".to_string(),
    )
    .await;

    let workdir_string = args.workdir.to_string_lossy().to_string();

    // 루프 시작 전 복구: 완료(done) 태스크 중 사이클 요약본이 없는 것을 즉시 생성한다.
    // 서버 재시작으로 CYCLE_END 처리가 누락된 경우를 대비한 1회성 복구다.
    {
        let summaries_dir = args
            .workdir
            .join(".agentCompany")
            .join("knowledge-base")
            .join("history")
            .join("summaries");
        // 복구 대상 태스크를 먼저 수집한다 (borrow 충돌 방지).
        let recovery_targets: Vec<(String, String)> = tasks
            .iter()
            .filter(|t| is_done_task_status(&t.status))
            .filter(|t| {
                let suffix = format!("-{}-summary.md", t.work_id);
                // summaries_dir 의 파일 목록을 동기 방식으로 확인한다.
                // async 컨텍스트이지만 blocking 없이 std::fs 를 사용해 간소화한다.
                match std::fs::read_dir(&summaries_dir) {
                    Ok(entries) => !entries
                        .filter_map(|e| e.ok())
                        .any(|e| e.file_name().to_string_lossy().ends_with(&suffix)),
                    Err(_) => true, // summaries_dir 없으면 요약 없음
                }
            })
            .map(|t| (t.work_id.clone(), t.title.clone()))
            .collect();

        for (recovery_work_id, recovery_title) in &recovery_targets {
            let msg = format!(
                "[cycle-summary-recovery] {} 요약본 누락 감지, 복구 시작",
                recovery_work_id
            );
            push_log_message(&args.push_tx, &workdir_string, "stdout", &msg);
            push_stdout(&args.logs, msg).await;
            generate_cycle_summary(CycleSummaryArgs {
                workdir: args.workdir.clone(),
                work_id: recovery_work_id.clone(),
                task_title: recovery_title.clone(),
                rag_engine_root: args.config.rag_engine_root.clone(),
                push_tx: args.push_tx.clone(),
                workdir_string: workdir_string.clone(),
                logs: args.logs.clone(),
                company_dir: args.paths.company_dir.clone(),
            })
            .await;
        }
    }

    loop {
        tokio::select! {
            reason = &mut stop_rx => {
                let reason = reason.unwrap_or_else(|_| "STOP".to_string());
                runtime_state.status = "stopped".to_string();
                runtime_state.updated_at = Utc::now().to_rfc3339();
                runtime_state.stopped_at = Some(Utc::now().to_rfc3339());
                runtime_state.reason = Some(reason.clone());

                if let Err(err) = args.repository.write_runtime_state(&args.paths, &runtime_state).await {
                    error!("failed to write stop runtime state: {}", err);
                }

                push_stdout(&args.logs, format!("[agent-company] 종료: {}", reason)).await;
                push_snapshot(&args.push_tx, &workdir_string, &args.repository, &args.paths, &args.logs, false).await;
                break;
            }
            _ = async {
                // sleep 이 만료되거나 외부에서 notify_one() 이 호출되면 즉시 깨어난다.
                let _ = tokio::time::timeout(
                    Duration::from_millis(args.config.loop_interval_ms),
                    args.loop_wakeup.notified(),
                )
                .await;
            } => {
                // Phase 57: 루프 일시정지 체크 — paused_workdirs에 포함된 경우 이번 iteration 스킵
                {
                    let state = args.execution_state.lock().await;
                    if state.paused_workdirs.contains(&workdir_string) {
                        drop(state);
                        tokio::time::sleep(Duration::from_millis(500)).await;
                        continue;
                    }
                }

                // 프로젝트 컨텍스트 주기 재분석 + 자동 팀 구성
                let refresh_interval = args.config.project_context_refresh_interval_sec;
                if refresh_interval > 0
                    && last_project_context_at.elapsed().as_secs() >= refresh_interval
                {
                    last_project_context_at = std::time::Instant::now();
                    let ctx_workdir = args.workdir.clone();
                    let repo_clone = args.repository.clone();
                    let push_clone = args.push_tx.clone();
                    tokio::spawn(async move {
                        let ctx = project_analyzer::analyze_project(&ctx_workdir).await;
                        match project_analyzer::save_project_context(&ctx_workdir, &ctx).await {
                            Ok(_) => {
                                info!(
                                    "project context refreshed: root={}, languages=[{}]",
                                    ctx.project_root,
                                    ctx.languages.join(", ")
                                );
                            }
                            Err(e) => {
                                warn!("project context refresh save failed: {e}");
                                return;
                            }
                        }
                        // Auto-compose team if stack changed
                        run_auto_compose_if_needed(&ctx_workdir, &ctx, &*repo_clone, &push_clone)
                            .await;
                    });
                }

                let now = Utc::now().to_rfc3339();
                let (operating_mode, policy_hash) = match read_runtime_policy_context(&args.paths).await
                {
                    Ok(value) => {
                        if last_blocked_transition.as_deref() == Some("SYSTEM::POLICY_CONTEXT") {
                            last_blocked_transition = None;
                        }
                        value
                    }
                    Err(err) => {
                        let blocked_key = "SYSTEM::POLICY_CONTEXT";
                        let error_line = format!("policy context read error: {}", err);
                        push_stderr(&args.logs, error_line.clone()).await;
                        push_log_message(&args.push_tx, &workdir_string, "stderr", &error_line);

                        if last_blocked_transition.as_deref() != Some(blocked_key) {
                            let fallback_mode = read_operating_mode_from_config(&args.paths)
                                .await
                                .unwrap_or_else(|_| OPERATING_MODE_ADAPTIVE.to_string());
                            let blocked_event = RuntimeEvent {
                                timestamp: now.clone(),
                                level: "warning".to_string(),
                                stage: "BLOCKED".to_string(),
                                agent: "policy-gate".to_string(),
                                workdir: workdir_string.clone(),
                                work_id: "-".to_string(),
                                operating_mode: fallback_mode.clone(),
                                risk_level: RISK_LEVEL_HIGH.to_string(),
                                policy_hash: "invalid".to_string(),
                                title: None,
                                message: format!("policy context unavailable: {}", err),
                                source: Some("policy-context".to_string()),
                            };

                            if let Some(processed) = runtime_state.processed_events.as_mut() {
                                *processed += 1;
                            }
                            runtime_state.updated_at = now.clone();

                            recent_events.insert(0, blocked_event.clone());
                            recent_events.truncate(20);

                            let live_state = LiveStateFile {
                                active_task: None,
                                last_event: Some(blocked_event.clone()),
                                recent_events: recent_events.clone(),
                            };

                            let _ = args.repository.append_event(&args.paths, &blocked_event).await;
                            let _ = args
                                .repository
                                .write_runtime_state(&args.paths, &runtime_state)
                                .await;
                            let _ = args.repository.write_live_state(&args.paths, &live_state).await;
                            let _ = append_metrics_event(
                                &args.paths,
                                json!({
                                    "eventType": "policy.blocked",
                                    "timestamp": blocked_event.timestamp,
                                    "workdir": blocked_event.workdir,
                                    "workId": blocked_event.work_id,
                                    "operatingMode": blocked_event.operating_mode,
                                    "riskLevel": blocked_event.risk_level,
                                    "policyHash": blocked_event.policy_hash,
                                    "reason": blocked_event.message,
                                }),
                                args.config.metrics_max_entries,
                            )
                            .await;

                            let log_line = format!(
                                "[{}] [{}] {}",
                                blocked_event.timestamp, blocked_event.agent, blocked_event.message
                            );
                            push_stdout(&args.logs, log_line.clone()).await;
                            push_log_message(&args.push_tx, &workdir_string, "stdout", &log_line);
                            push_snapshot(
                                &args.push_tx,
                                &workdir_string,
                                &args.repository,
                                &args.paths,
                                &args.logs,
                                true,
                            )
                            .await;
                        }

                        last_blocked_transition = Some(blocked_key.to_string());
                        continue;
                    }
                };
                if let Some(previous_policy_hash) = last_policy_hash.clone()
                    && previous_policy_hash != policy_hash
                {
                    let tracked_work_id = tasks
                        .get(task_index)
                        .map(|task| task.work_id.clone())
                        .or_else(|| tasks.first().map(|task| task.work_id.clone()));
                    let tracked_work_id = tracked_work_id.unwrap_or_else(|| "-".to_string());
                    policy_reapproval_work_id = Some(tracked_work_id.clone());
                    last_blocked_transition = None;
                    if let Err(err) = append_metrics_event(
                        &args.paths,
                        json!({
                            "eventType": "policy.changed",
                            "timestamp": now.clone(),
                            "workdir": workdir_string.clone(),
                            "workId": tracked_work_id,
                            "operatingMode": operating_mode.clone(),
                            "previousPolicyHash": previous_policy_hash,
                            "policyHash": policy_hash.clone(),
                            "requiresReapproval": true,
                        }),
                        args.config.metrics_max_entries,
                    )
                    .await
                    {
                        error!("failed to append policy.changed metric event: {}", err);
                    }
                }
                last_policy_hash = Some(policy_hash.clone());
                let approval_rules = match load_approval_rules(&args.paths, &operating_mode).await {
                    Ok(value) => {
                        if last_blocked_transition.as_deref() == Some("SYSTEM::APPROVAL_RULES") {
                            last_blocked_transition = None;
                        }
                        value
                    }
                    Err(err) => {
                        let blocked_key = "SYSTEM::APPROVAL_RULES";
                        let error_line = format!("approval rules read error: {}", err);
                        push_stderr(&args.logs, error_line.clone()).await;
                        push_log_message(&args.push_tx, &workdir_string, "stderr", &error_line);

                        if last_blocked_transition.as_deref() != Some(blocked_key) {
                            let blocked_event = RuntimeEvent {
                                timestamp: now.clone(),
                                level: "warning".to_string(),
                                stage: "BLOCKED".to_string(),
                                agent: "policy-gate".to_string(),
                                workdir: workdir_string.clone(),
                                work_id: "-".to_string(),
                                operating_mode: operating_mode.clone(),
                                risk_level: RISK_LEVEL_HIGH.to_string(),
                                policy_hash: policy_hash.clone(),
                                title: None,
                                message: format!("approval matrix unavailable: {}", err),
                                source: Some("approval-matrix".to_string()),
                            };

                            if let Some(processed) = runtime_state.processed_events.as_mut() {
                                *processed += 1;
                            }
                            runtime_state.updated_at = now.clone();

                            recent_events.insert(0, blocked_event.clone());
                            recent_events.truncate(20);

                            let live_state = LiveStateFile {
                                active_task: None,
                                last_event: Some(blocked_event.clone()),
                                recent_events: recent_events.clone(),
                            };

                            let _ = args.repository.append_event(&args.paths, &blocked_event).await;
                            let _ = args
                                .repository
                                .write_runtime_state(&args.paths, &runtime_state)
                                .await;
                            let _ = args.repository.write_live_state(&args.paths, &live_state).await;
                            let _ = append_metrics_event(
                                &args.paths,
                                json!({
                                    "eventType": "policy.blocked",
                                    "timestamp": blocked_event.timestamp,
                                    "workdir": blocked_event.workdir,
                                    "workId": blocked_event.work_id,
                                    "operatingMode": blocked_event.operating_mode,
                                    "riskLevel": blocked_event.risk_level,
                                    "policyHash": blocked_event.policy_hash,
                                    "reason": blocked_event.message,
                                    "blockedType": "approval-matrix",
                                }),
                                args.config.metrics_max_entries,
                            )
                            .await;

                            let log_line = format!(
                                "[{}] [{}] {}",
                                blocked_event.timestamp, blocked_event.agent, blocked_event.message
                            );
                            push_stdout(&args.logs, log_line.clone()).await;
                            push_log_message(&args.push_tx, &workdir_string, "stdout", &log_line);
                            push_snapshot(
                                &args.push_tx,
                                &workdir_string,
                                &args.repository,
                                &args.paths,
                                &args.logs,
                                true,
                            )
                            .await;
                        }
                        last_blocked_transition = Some(blocked_key.to_string());
                        continue;
                    }
                };

                if let Ok(latest_tasks) = args.repository.read_tasks(&args.paths).await {
                    tasks = latest_tasks;
                    if task_index >= tasks.len() {
                        task_index = find_next_runnable_task_index(&tasks, 0).unwrap_or(tasks.len());
                        stage_index = 0;
                    } else if stage_index == 0
                        && tasks
                            .get(task_index)
                            .is_some_and(|task| is_done_task_status(&task.status))
                    {
                        task_index = find_next_runnable_task_index(&tasks, task_index + 1)
                            .unwrap_or(tasks.len());
                    }
                }

                let Some(active_task) = tasks.get_mut(task_index) else {
                    let idle_event = RuntimeEvent {
                        timestamp: now.clone(),
                        level: "info".to_string(),
                        stage: "IDLE".to_string(),
                        agent: "chief-integration".to_string(),
                        workdir: workdir_string.clone(),
                        work_id: "-".to_string(),
                        operating_mode: operating_mode.clone(),
                        risk_level: RISK_LEVEL_UNKNOWN.to_string(),
                        policy_hash: policy_hash.clone(),
                        title: None,
                        message: "처리할 작업이 없어 대기 중입니다.".to_string(),
                        source: None,
                    };

                    if let Some(processed) = runtime_state.processed_events.as_mut() {
                        *processed += 1;
                    }
                    runtime_state.updated_at = now.clone();

                    recent_events.insert(0, idle_event.clone());
                    recent_events.truncate(20);

                    let live = LiveStateFile {
                        active_task: None,
                        last_event: Some(idle_event.clone()),
                        recent_events: recent_events.clone(),
                    };

                    let _ = args.repository.append_event(&args.paths, &idle_event).await;
                    let _ = args.repository.write_runtime_state(&args.paths, &runtime_state).await;
                    let _ = args.repository.write_live_state(&args.paths, &live).await;

                    push_stdout(
                        &args.logs,
                        format!("[{}] [{}] {}", idle_event.timestamp, idle_event.agent, idle_event.message),
                    )
                    .await;
                    push_log_message(&args.push_tx, &workdir_string, "stdout", &format!("[{}] [{}] {}", idle_event.timestamp, idle_event.agent, idle_event.message));
                    push_snapshot(&args.push_tx, &workdir_string, &args.repository, &args.paths, &args.logs, true).await;
                    continue;
                };

                // --- Determine execution mode for this task ---
                let exec_mode: ExecutionMode = active_task
                    .execution_mode
                    .as_deref()
                    .and_then(ExecutionMode::from_str_opt)
                    .unwrap_or_else(|| {
                        let score =
                            organization_routing::compute_task_complexity_score(active_task);
                        let mode = determine_execution_mode(score);
                        active_task.execution_mode = Some(mode.as_str().to_string());
                        mode
                    });
                let mode_stages = stages_for_mode(exec_mode);

                if stage_index == 0
                    && let Ok(stage_from_status) =
                        normalize_runtime_stage_from_status(active_task.status.as_str())
                    && let Some(mapped_stage_index) =
                        mode_stages.iter().position(|candidate| *candidate == stage_from_status)
                {
                    stage_index = mapped_stage_index;
                }

                if let Some(reapproval_work_id) = policy_reapproval_work_id.clone() {
                    let transition_key = build_transition_key("PLAN", "WORK");
                    let reapproval_key =
                        format!("{}::{}::POLICY_REAPPROVAL", reapproval_work_id, transition_key);
                    let approved = match has_approved_transition(
                        &args.paths,
                        &reapproval_work_id,
                        &operating_mode,
                        "PLAN",
                        "WORK",
                        &policy_hash,
                    )
                    .await
                    {
                        Ok(value) => value,
                        Err(err) => {
                            let error_line = format!(
                                "policy reapproval check error ({}): {}",
                                transition_key, err
                            );
                            push_stderr(&args.logs, error_line.clone()).await;
                            push_log_message(&args.push_tx, &workdir_string, "stderr", &error_line);
                            continue;
                        }
                    };
                    if !approved {
                        if last_blocked_transition.as_deref() != Some(reapproval_key.as_str()) {
                            let blocked_event = RuntimeEvent {
                                timestamp: now.clone(),
                                level: "warning".to_string(),
                                stage: "BLOCKED".to_string(),
                                agent: "policy-gate".to_string(),
                                workdir: workdir_string.clone(),
                                work_id: reapproval_work_id.clone(),
                                operating_mode: operating_mode.clone(),
                                risk_level: RISK_LEVEL_HIGH.to_string(),
                                policy_hash: policy_hash.clone(),
                                title: Some(active_task.title.clone()),
                                message: format!(
                                    "policy hash changed. transition {} must be re-approved before continuing.",
                                    transition_key
                                ),
                                source: Some("policy-reapproval".to_string()),
                            };

                            if let Some(processed) = runtime_state.processed_events.as_mut() {
                                *processed += 1;
                            }
                            runtime_state.updated_at = now.clone();

                            recent_events.insert(0, blocked_event.clone());
                            recent_events.truncate(20);

                            let live_state = LiveStateFile {
                                active_task: Some(active_task.clone()),
                                last_event: Some(blocked_event.clone()),
                                recent_events: recent_events.clone(),
                            };

                            let _ = args.repository.append_event(&args.paths, &blocked_event).await;
                            let _ = args
                                .repository
                                .write_runtime_state(&args.paths, &runtime_state)
                                .await;
                            let _ = args.repository.write_live_state(&args.paths, &live_state).await;
                            let _ = append_metrics_event(
                                &args.paths,
                                json!({
                                    "eventType": "approval.blocked",
                                    "timestamp": blocked_event.timestamp,
                                    "workdir": blocked_event.workdir,
                                    "workId": blocked_event.work_id,
                                    "operatingMode": blocked_event.operating_mode,
                                    "riskLevel": blocked_event.risk_level,
                                    "policyHash": blocked_event.policy_hash,
                                    "transitionKey": transition_key,
                                    "fromStage": "PLAN",
                                    "toStage": "WORK",
                                    "blockedType": "policy-changed-reapproval",
                                }),
                                args.config.metrics_max_entries,
                            )
                            .await;

                            let log_line = format!(
                                "[{}] [{}] {}",
                                blocked_event.timestamp, blocked_event.agent, blocked_event.message
                            );
                            push_stdout(&args.logs, log_line.clone()).await;
                            push_log_message(&args.push_tx, &workdir_string, "stdout", &log_line);
                            push_snapshot(
                                &args.push_tx,
                                &workdir_string,
                                &args.repository,
                                &args.paths,
                                &args.logs,
                                true,
                            )
                            .await;
                        }
                        last_blocked_transition = Some(reapproval_key);
                        continue;
                    }
                    policy_reapproval_work_id = None;
                    if last_blocked_transition
                        .as_deref()
                        .is_some_and(|value| value.ends_with("::POLICY_REAPPROVAL"))
                    {
                        last_blocked_transition = None;
                    }
                }

                let stage = mode_stages[stage_index];
                let waiting_cycle_end_approval =
                    stage_index >= mode_stages.len() - 1 && active_task.status == "done";
                if waiting_cycle_end_approval {
                    // Solo 모드: 승인 없이 자동 CYCLE_END
                    if exec_mode == ExecutionMode::Solo {
                        let solo_end_log = format!(
                            "[{}] [solo-auto] task {} Solo 모드 자동 완료 (SOLO_EXECUTE → CYCLE_END)",
                            Utc::now().to_rfc3339(),
                            active_task.work_id
                        );
                        push_stdout(&args.logs, solo_end_log.clone()).await;
                        push_log_message(&args.push_tx, &workdir_string, "stdout", &solo_end_log);

                        // skip all approval gates — go directly to CYCLE_END completion below
                    } else {
                    let from_stage = mode_stages[mode_stages.len() - 1];
                    let to_stage = "CYCLE_END";
                    let transition_key = build_transition_key(from_stage, to_stage);
                    let split_backlog_gate_required =
                        task_requires_runtime_control_split_backlog_gate(active_task);
                    let auto_follow_up_enabled = args
                        .repository
                        .read_user_settings()
                        .await
                        .ok()
                        .map(|settings| {
                            normalize_runtime_user_settings(settings)
                                .execution
                                .directive_auto_approve
                        })
                        .unwrap_or(false);
                    let follow_up = if auto_follow_up_enabled || split_backlog_gate_required {
                        build_compound_follow_up_suggestion(
                            &args.workdir,
                            &active_task.work_id,
                            &active_task.title,
                        )
                        .await
                    } else {
                        None
                    };
                    let mut has_registered_follow_up = false;

                    if let Some(follow_up) = follow_up.as_ref() {
                        has_registered_follow_up =
                            match read_directive_records_for_paths(&args.paths).await {
                                Ok(directives) => {
                                    has_follow_up_directive_record(&directives, &active_task.work_id)
                                }
                                Err(err) => {
                                    let error_line =
                                        format!("follow-up directive read error: {}", err);
                                    push_stderr(&args.logs, error_line.clone()).await;
                                    push_log_message(
                                        &args.push_tx,
                                        &workdir_string,
                                        "stderr",
                                        &error_line,
                                    );
                                    false
                                }
                            };

                        if !has_registered_follow_up && auto_follow_up_enabled {
                            match register_auto_compound_follow_up_directive(
                                &args.repository,
                                &args.paths,
                                &workdir_string,
                                active_task,
                                &operating_mode,
                                &policy_hash,
                                &follow_up.directive_draft,
                                args.config.metrics_max_entries,
                            )
                            .await
                            {
                                Ok(Some(registered)) => {
                                    let auto_line = format!(
                                        "[{}] [follow-up-auto] originWorkId={} directiveId={} workId={} (trigger={})",
                                        Utc::now().to_rfc3339(),
                                        active_task.work_id,
                                        registered.directive_id,
                                        registered.work_id,
                                        transition_key
                                    );
                                    push_stdout(&args.logs, auto_line.clone()).await;
                                    push_log_message(
                                        &args.push_tx,
                                        &workdir_string,
                                        "stdout",
                                        &auto_line,
                                    );
                                    args.loop_wakeup.notify_one();
                                    has_registered_follow_up = true;
                                    push_snapshot(
                                        &args.push_tx,
                                        &workdir_string,
                                        &args.repository,
                                        &args.paths,
                                        &args.logs,
                                        true,
                                    )
                                    .await;
                                }
                                Ok(None) => {
                                    has_registered_follow_up = true;
                                }
                                Err(err) => {
                                    let error_line = format!(
                                        "follow-up directive auto registration failed (workId={}): {}",
                                        active_task.work_id, err
                                    );
                                    push_stderr(&args.logs, error_line.clone()).await;
                                    push_log_message(
                                        &args.push_tx,
                                        &workdir_string,
                                        "stderr",
                                        &error_line,
                                    );
                                }
                            }
                        }
                    }

                    if split_backlog_gate_required {
                        let split_gate_key = format!(
                            "{}::{}{}",
                            active_task.work_id,
                            transition_key,
                            RUNTIME_CONTROL_SPLIT_BACKLOG_BLOCKED_SUFFIX
                        );
                        if let Some(follow_up) = follow_up.as_ref() {
                            if !has_registered_follow_up {
                                if last_blocked_transition.as_deref() != Some(split_gate_key.as_str()) {
                                    let marker = follow_up_directive_marker(&active_task.work_id);
                                    let blocked_event = RuntimeEvent {
                                        timestamp: now.clone(),
                                        level: "warning".to_string(),
                                        stage: "BLOCKED".to_string(),
                                        agent: "policy-gate".to_string(),
                                        workdir: workdir_string.clone(),
                                        work_id: active_task.work_id.clone(),
                                        operating_mode: operating_mode.clone(),
                                        risk_level: RISK_LEVEL_HIGH.to_string(),
                                        policy_hash: policy_hash.clone(),
                                        title: Some(active_task.title.clone()),
                                        message: format!(
                                            "runtime_control.rs split backlog follow-up directive required before {}. register CEO directive with marker {}. hint: {}",
                                            transition_key,
                                            marker,
                                            follow_up.summary
                                        ),
                                        source: Some("approval-gate-followup".to_string()),
                                    };

                                    if let Some(processed) = runtime_state.processed_events.as_mut() {
                                        *processed += 1;
                                    }
                                    runtime_state.updated_at = now.clone();

                                    recent_events.insert(0, blocked_event.clone());
                                    recent_events.truncate(20);

                                    let live_state = LiveStateFile {
                                        active_task: Some(active_task.clone()),
                                        last_event: Some(blocked_event.clone()),
                                        recent_events: recent_events.clone(),
                                    };

                                    let _ =
                                        args.repository.append_event(&args.paths, &blocked_event).await;
                                    let _ = args
                                        .repository
                                        .write_runtime_state(&args.paths, &runtime_state)
                                        .await;
                                    let _ =
                                        args.repository.write_live_state(&args.paths, &live_state).await;
                                    let _ = append_metrics_event(
                                        &args.paths,
                                        json!({
                                            "eventType": "approval.blocked",
                                            "timestamp": blocked_event.timestamp,
                                            "workdir": blocked_event.workdir,
                                            "workId": blocked_event.work_id,
                                            "operatingMode": blocked_event.operating_mode,
                                            "riskLevel": blocked_event.risk_level,
                                            "policyHash": blocked_event.policy_hash,
                                            "transitionKey": transition_key,
                                            "fromStage": from_stage,
                                            "toStage": to_stage,
                                            "blockedType": "runtime-control-split-backlog",
                                            "requiredDirectiveMarker": marker,
                                            "directiveDraft": follow_up.directive_draft,
                                        }),
                                        args.config.metrics_max_entries,
                                    )
                                    .await;

                                    let log_line = format!(
                                        "[{}] [{}] {}",
                                        blocked_event.timestamp,
                                        blocked_event.agent,
                                        blocked_event.message
                                    );
                                    push_stdout(&args.logs, log_line.clone()).await;
                                    push_log_message(
                                        &args.push_tx,
                                        &workdir_string,
                                        "stdout",
                                        &log_line,
                                    );
                                    push_snapshot(
                                        &args.push_tx,
                                        &workdir_string,
                                        &args.repository,
                                        &args.paths,
                                        &args.logs,
                                        true,
                                    )
                                    .await;
                                }

                                last_blocked_transition = Some(split_gate_key);
                                continue;
                            }

                            if last_blocked_transition.as_deref() == Some(split_gate_key.as_str()) {
                                last_blocked_transition = None;
                            }
                        } else if last_blocked_transition.as_deref() == Some(split_gate_key.as_str()) {
                            last_blocked_transition = None;
                        }
                    }

                    let completed_risk_level = normalize_task_risk(active_task);
                    let follow_up_directive_status = ensure_compound_follow_up_directive(
                        &args.repository,
                        &args.paths,
                        &args.workdir,
                        &workdir_string,
                        &active_task.work_id,
                        &active_task.title,
                        &operating_mode,
                        &completed_risk_level,
                        &policy_hash,
                        &args.logs,
                        &args.push_tx,
                        args.config.metrics_max_entries,
                    )
                    .await;
                    if follow_up_directive_status.enqueued {
                        args.loop_wakeup.notify_one();
                    }

                    if find_approval_rule(&approval_rules, from_stage, to_stage).is_some() {
                        let blocked_key = format!("{}::{}", active_task.work_id, transition_key);
                        let approved = match has_approved_transition(
                            &args.paths,
                            &active_task.work_id,
                            &operating_mode,
                            from_stage,
                            to_stage,
                            &policy_hash,
                        )
                        .await
                        {
                            Ok(value) => value,
                            Err(err) => {
                                let error_line =
                                    format!("approval check error ({}): {}", transition_key, err);
                                push_stderr(&args.logs, error_line.clone()).await;
                                push_log_message(
                                    &args.push_tx,
                                    &workdir_string,
                                    "stderr",
                                    &error_line,
                                );
                                continue;
                            }
                        };

                        if !approved {
                            // directive_auto_approve=true 이면 누락된 승인 이벤트를 자동 주입한다.
                            // (재시작 후 복구, 레거시 task 등 승인이 미리 생성되지 않은 케이스 대응)
                            let auto_approve_enabled = args
                                .repository
                                .read_user_settings()
                                .await
                                .ok()
                                .map(|s| normalize_runtime_user_settings(s).execution.directive_auto_approve)
                                .unwrap_or(false);

                            if auto_approve_enabled {
                                let directive_id = active_task
                                    .directive_id
                                    .as_deref()
                                    .unwrap_or("directive-unknown");
                                let _ = append_metrics_event(
                                    &args.paths,
                                    json!({
                                        "eventType": "approval.validated",
                                        "timestamp": Utc::now().to_rfc3339(),
                                        "workdir": workdir_string,
                                        "directiveId": directive_id,
                                        "workId": active_task.work_id,
                                        "operatingMode": operating_mode,
                                        "riskLevel": normalize_task_risk(active_task),
                                        "policyHash": policy_hash,
                                        "transitionKey": transition_key,
                                        "fromStage": from_stage,
                                        "toStage": to_stage,
                                        "requiredOrgLevels": ["orchestrator"],
                                        "requiresUserApproval": false,
                                        "allowed": true,
                                        "approver": {
                                            "agentId": active_task.assignee,
                                            "displayName": "auto-chief",
                                            "orgLevel": "orchestrator",
                                            "roleName": "strategy-chief",
                                        },
                                        "reason": "directive_auto_approve=true: self-healing 승인 이벤트 자동 주입",
                                    }),
                                    args.config.metrics_max_entries,
                                )
                                .await;
                                last_blocked_transition = None;
                                continue;
                            }

                            if last_blocked_transition.as_deref() != Some(blocked_key.as_str()) {
                                let blocked_event = RuntimeEvent {
                                    timestamp: now.clone(),
                                    level: "warning".to_string(),
                                    stage: "BLOCKED".to_string(),
                                    agent: "policy-gate".to_string(),
                                    workdir: workdir_string.clone(),
                                    work_id: active_task.work_id.clone(),
                                    operating_mode: operating_mode.clone(),
                                    risk_level: RISK_LEVEL_HIGH.to_string(),
                                    policy_hash: policy_hash.clone(),
                                    title: Some(active_task.title.clone()),
                                    message: format!(
                                        "approval required for transition {}. validate approval first.",
                                        transition_key
                                    ),
                                    source: Some("approval-gate".to_string()),
                                };

                                if let Some(processed) = runtime_state.processed_events.as_mut() {
                                    *processed += 1;
                                }
                                runtime_state.updated_at = now.clone();

                                recent_events.insert(0, blocked_event.clone());
                                recent_events.truncate(20);

                                let live_state = LiveStateFile {
                                    active_task: Some(active_task.clone()),
                                    last_event: Some(blocked_event.clone()),
                                    recent_events: recent_events.clone(),
                                };

                                let _ = args.repository.append_event(&args.paths, &blocked_event).await;
                                let _ = args
                                    .repository
                                    .write_runtime_state(&args.paths, &runtime_state)
                                    .await;
                                let _ = args.repository.write_live_state(&args.paths, &live_state).await;
                                let _ = append_metrics_event(
                                    &args.paths,
                                    json!({
                                        "eventType": "approval.blocked",
                                        "timestamp": blocked_event.timestamp,
                                        "workdir": blocked_event.workdir,
                                        "workId": blocked_event.work_id,
                                        "operatingMode": blocked_event.operating_mode,
                                        "riskLevel": blocked_event.risk_level,
                                        "policyHash": blocked_event.policy_hash,
                                        "transitionKey": transition_key,
                                        "fromStage": from_stage,
                                        "toStage": to_stage,
                                    }),
                                    args.config.metrics_max_entries,
                                )
                                .await;

                                let log_line = format!(
                                    "[{}] [{}] {}",
                                    blocked_event.timestamp, blocked_event.agent, blocked_event.message
                                );
                                push_stdout(&args.logs, log_line.clone()).await;
                                push_log_message(&args.push_tx, &workdir_string, "stdout", &log_line);
                                push_snapshot(
                                    &args.push_tx,
                                    &workdir_string,
                                    &args.repository,
                                    &args.paths,
                                    &args.logs,
                                    true,
                                )
                                .await;
                            }

                            last_blocked_transition = Some(blocked_key.clone());
                            let origin_work_id = active_task.work_id.clone();
                            let origin_risk_level = normalize_task_risk(active_task);
                            let _ = active_task;
                            if follow_up_directive_status.ready
                                && let Some(next_index) =
                                    find_next_runnable_task_index_for_follow_up_chain(
                                        &tasks, task_index,
                                    )
                            {
                                let next_work_id = tasks
                                    .get(next_index)
                                    .map(|task| task.work_id.clone())
                                    .unwrap_or_else(|| "-".to_string());
                                let chain_line = format!(
                                    "[{}] [follow-up-auto] CYCLE_END 승인 대기(workId={}) 중 후속 task {} 실행을 계속합니다.",
                                    Utc::now().to_rfc3339(),
                                    origin_work_id,
                                    next_work_id
                                );
                                push_stdout(&args.logs, chain_line.clone()).await;
                                push_log_message(
                                    &args.push_tx,
                                    &workdir_string,
                                    "stdout",
                                    &chain_line,
                                );
                                let _ = append_metrics_event(
                                    &args.paths,
                                    json!({
                                        "eventType": "followup.auto.chain.continued",
                                        "timestamp": Utc::now().to_rfc3339(),
                                        "workdir": workdir_string.clone(),
                                        "originWorkId": origin_work_id,
                                        "nextWorkId": next_work_id,
                                        "operatingMode": operating_mode.clone(),
                                        "riskLevel": origin_risk_level,
                                        "policyHash": policy_hash.clone(),
                                        "transitionKey": transition_key,
                                        "blockedType": "approval-required",
                                    }),
                                    args.config.metrics_max_entries,
                                )
                                .await;
                                task_index = next_index;
                                stage_index = 0;
                            }
                            continue;
                        }

                        let user_blocked_key =
                            format!("{}::{}::USER_FINAL", active_task.work_id, transition_key);
                        let user_approved = match has_user_approved_transition(
                            &args.paths,
                            &active_task.work_id,
                            &operating_mode,
                            &transition_key,
                            &policy_hash,
                        )
                        .await
                        {
                            Ok(value) => value,
                            Err(err) => {
                                let error_line = format!(
                                    "user approval check error ({}): {}",
                                    transition_key, err
                                );
                                push_stderr(&args.logs, error_line.clone()).await;
                                push_log_message(
                                    &args.push_tx,
                                    &workdir_string,
                                    "stderr",
                                    &error_line,
                                );
                                continue;
                            }
                        };
                        if !user_approved {
                            if last_blocked_transition.as_deref() != Some(user_blocked_key.as_str()) {
                                let blocked_event = RuntimeEvent {
                                    timestamp: now.clone(),
                                    level: "warning".to_string(),
                                    stage: "BLOCKED".to_string(),
                                    agent: "policy-gate".to_string(),
                                    workdir: workdir_string.clone(),
                                    work_id: active_task.work_id.clone(),
                                    operating_mode: operating_mode.clone(),
                                    risk_level: RISK_LEVEL_HIGH.to_string(),
                                    policy_hash: policy_hash.clone(),
                                    title: Some(active_task.title.clone()),
                                    message: format!(
                                        "user final approval required for transition {}.",
                                        transition_key
                                    ),
                                    source: Some("approval-gate-user".to_string()),
                                };

                                if let Some(processed) = runtime_state.processed_events.as_mut() {
                                    *processed += 1;
                                }
                                runtime_state.updated_at = now.clone();

                                recent_events.insert(0, blocked_event.clone());
                                recent_events.truncate(20);

                                let live_state = LiveStateFile {
                                    active_task: Some(active_task.clone()),
                                    last_event: Some(blocked_event.clone()),
                                    recent_events: recent_events.clone(),
                                };

                                let _ = args.repository.append_event(&args.paths, &blocked_event).await;
                                let _ = args
                                    .repository
                                    .write_runtime_state(&args.paths, &runtime_state)
                                    .await;
                                let _ = args.repository.write_live_state(&args.paths, &live_state).await;
                                let _ = append_metrics_event(
                                    &args.paths,
                                    json!({
                                        "eventType": "approval.blocked",
                                        "timestamp": blocked_event.timestamp,
                                        "workdir": blocked_event.workdir,
                                        "workId": blocked_event.work_id,
                                        "operatingMode": blocked_event.operating_mode,
                                        "riskLevel": blocked_event.risk_level,
                                        "policyHash": blocked_event.policy_hash,
                                        "transitionKey": transition_key,
                                        "fromStage": from_stage,
                                        "toStage": to_stage,
                                        "blockedType": "user-final-approval",
                                    }),
                                    args.config.metrics_max_entries,
                                )
                                .await;

                                let log_line = format!(
                                    "[{}] [{}] {}",
                                    blocked_event.timestamp, blocked_event.agent, blocked_event.message
                                );
                                push_stdout(&args.logs, log_line.clone()).await;
                                push_log_message(&args.push_tx, &workdir_string, "stdout", &log_line);
                                push_snapshot(
                                    &args.push_tx,
                                    &workdir_string,
                                    &args.repository,
                                    &args.paths,
                                    &args.logs,
                                    true,
                                )
                                .await;
                            }

                            last_blocked_transition = Some(user_blocked_key.clone());
                            let origin_work_id = active_task.work_id.clone();
                            let origin_risk_level = normalize_task_risk(active_task);
                            let _ = active_task;
                            if follow_up_directive_status.ready
                                && let Some(next_index) =
                                    find_next_runnable_task_index_for_follow_up_chain(
                                        &tasks, task_index,
                                    )
                            {
                                let next_work_id = tasks
                                    .get(next_index)
                                    .map(|task| task.work_id.clone())
                                    .unwrap_or_else(|| "-".to_string());
                                let chain_line = format!(
                                    "[{}] [follow-up-auto] 사용자 최종 승인 대기(workId={}) 중 후속 task {} 실행을 계속합니다.",
                                    Utc::now().to_rfc3339(),
                                    origin_work_id,
                                    next_work_id
                                );
                                push_stdout(&args.logs, chain_line.clone()).await;
                                push_log_message(
                                    &args.push_tx,
                                    &workdir_string,
                                    "stdout",
                                    &chain_line,
                                );
                                let _ = append_metrics_event(
                                    &args.paths,
                                    json!({
                                        "eventType": "followup.auto.chain.continued",
                                        "timestamp": Utc::now().to_rfc3339(),
                                        "workdir": workdir_string.clone(),
                                        "originWorkId": origin_work_id,
                                        "nextWorkId": next_work_id,
                                        "operatingMode": operating_mode.clone(),
                                        "riskLevel": origin_risk_level,
                                        "policyHash": policy_hash.clone(),
                                        "transitionKey": transition_key,
                                        "blockedType": "user-final-approval",
                                    }),
                                    args.config.metrics_max_entries,
                                )
                                .await;
                                task_index = next_index;
                                stage_index = 0;
                            }
                            continue;
                        }

                        last_blocked_transition = None;
                    }
                    } // end of else (non-Solo approval path)

                    // CYCLE_END 완료 — 백그라운드에서 사이클 요약본 생성
                    {
                        let summary_work_id = active_task.work_id.clone();
                        let summary_title = active_task.title.clone();
                        let summary_workdir = args.workdir.clone();
                        let summary_company_dir = args.paths.company_dir.clone();
                        let summary_rag_root = args.config.rag_engine_root.clone();
                        let summary_push_tx = args.push_tx.clone();
                        let summary_workdir_string = workdir_string.clone();
                        let summary_logs = args.logs.clone();
                        tokio::spawn(async move {
                            generate_cycle_summary(CycleSummaryArgs {
                                workdir: summary_workdir,
                                work_id: summary_work_id,
                                task_title: summary_title,
                                rag_engine_root: summary_rag_root,
                                push_tx: summary_push_tx,
                                workdir_string: summary_workdir_string,
                                logs: summary_logs,
                                company_dir: summary_company_dir,
                            })
                            .await
                        });
                    }

                    // Experience Store + Reflection Engine (generate_cycle_summary와 병렬)
                    {
                        let ep_work_id = active_task.work_id.clone();
                        let ep_title = active_task.title.clone();
                        let ep_directive_id = active_task.directive_id.clone();
                        let ep_assignee = active_task.assignee.clone();
                        let ep_verification_commands = active_task.verification_commands.clone();
                        let ep_execution_mode = active_task.execution_mode.clone();
                        // Phase 21: 마지막 커밋의 변경 파일 목록 수집
                        let ep_changed_files =
                            read_last_commit_changed_files(&args.workdir).await;
                        let ep_workdir = args.workdir.clone();
                        let ep_company_dir = args.paths.company_dir.clone();
                        let ep_paths = args.paths.clone();
                        let ep_rag_root = args.config.rag_engine_root.clone();
                        let ep_push_tx = args.push_tx.clone();
                        let ep_workdir_string = workdir_string.clone();
                        let ep_logs = args.logs.clone();
                        tokio::spawn(async move {
                            run_experience_and_reflection(ExperienceReflectionSpawnArgs {
                                work_id: ep_work_id,
                                task_title: ep_title,
                                directive_id: ep_directive_id,
                                assignee: ep_assignee,
                                workdir: ep_workdir,
                                company_dir: ep_company_dir,
                                paths: ep_paths,
                                rag_engine_root: ep_rag_root,
                                push_tx: ep_push_tx,
                                workdir_string: ep_workdir_string,
                                logs: ep_logs,
                                verification_commands: ep_verification_commands,
                                changed_files: ep_changed_files,
                                execution_mode: ep_execution_mode,
                            })
                            .await
                        });
                    }

                    let completed_work_id = active_task.work_id.clone();
                    let _ = active_task;
                    // CYCLE_END 직후 capacity를 재평가해 chief 제외 role(lead/member)을 자동 scale-in/out한다.
                    let _ = write_tasks_with_merge(&args.repository, &args.paths, &tasks).await;
                    let runtime_service = RuntimeControlService {
                        repository: args.repository.clone(),
                        llm: args.llm.clone(),
                        config: args.config.clone(),
                        state: args.execution_state.clone(),
                        push_tx: args.push_tx.clone(),
                        loop_wakeups: Arc::new(Mutex::new(HashMap::new())),
                    };
                    let reconcile_reason =
                        format!("cycle-end-auto-reconcile:{}", completed_work_id);
                    if let Err(err) = runtime_service
                        .reconcile_scaling(workdir_string.clone(), None, Some(reconcile_reason))
                        .await
                    {
                        let error_line = format!(
                            "cycle-end scaling reconcile failed (workId={}): {}",
                            completed_work_id, err
                        );
                        push_stderr(&args.logs, error_line.clone()).await;
                        push_log_message(&args.push_tx, &workdir_string, "stderr", &error_line);
                    }

                    stage_index = 0;
                    task_index =
                        find_next_runnable_task_index(&tasks, task_index + 1).unwrap_or(tasks.len());
                    let _ = write_tasks_with_merge(&args.repository, &args.paths, &tasks).await;
                    push_snapshot(
                        &args.push_tx,
                        &workdir_string,
                        &args.repository,
                        &args.paths,
                        &args.logs,
                        true,
                    )
                    .await;
                    continue;
                }

                if stage_index > 0 {
                    let from_stage = mode_stages[stage_index - 1];
                    if find_approval_rule(&approval_rules, from_stage, stage).is_some() {
                        let transition_key = build_transition_key(from_stage, stage);
                        let blocked_key = format!("{}::{}", active_task.work_id, transition_key);
                        let approved = match has_approved_transition(
                            &args.paths,
                            &active_task.work_id,
                            &operating_mode,
                            from_stage,
                            stage,
                            &policy_hash,
                        )
                        .await
                        {
                            Ok(value) => value,
                            Err(err) => {
                                let error_line = format!(
                                    "approval check error ({}): {}",
                                    transition_key, err
                                );
                                push_stderr(&args.logs, error_line.clone()).await;
                                push_log_message(&args.push_tx, &workdir_string, "stderr", &error_line);
                                continue;
                            }
                        };

                        if !approved {
                            // directive_auto_approve=true 이면 누락된 승인 이벤트를 자동 주입한다.
                            let auto_approve_enabled = args
                                .repository
                                .read_user_settings()
                                .await
                                .ok()
                                .map(|s| normalize_runtime_user_settings(s).execution.directive_auto_approve)
                                .unwrap_or(false);

                            if auto_approve_enabled {
                                let directive_id = active_task
                                    .directive_id
                                    .as_deref()
                                    .unwrap_or("directive-unknown");
                                let _ = append_metrics_event(
                                    &args.paths,
                                    json!({
                                        "eventType": "approval.validated",
                                        "timestamp": Utc::now().to_rfc3339(),
                                        "workdir": workdir_string,
                                        "directiveId": directive_id,
                                        "workId": active_task.work_id,
                                        "operatingMode": operating_mode,
                                        "riskLevel": normalize_task_risk(active_task),
                                        "policyHash": policy_hash,
                                        "transitionKey": transition_key,
                                        "fromStage": from_stage,
                                        "toStage": stage,
                                        "requiredOrgLevels": ["orchestrator"],
                                        "requiresUserApproval": false,
                                        "allowed": true,
                                        "approver": {
                                            "agentId": active_task.assignee,
                                            "displayName": "auto-chief",
                                            "orgLevel": "orchestrator",
                                            "roleName": "strategy-chief",
                                        },
                                        "reason": "directive_auto_approve=true: self-healing 승인 이벤트 자동 주입",
                                    }),
                                    args.config.metrics_max_entries,
                                )
                                .await;
                                last_blocked_transition = None;
                                continue;
                            }

                            if last_blocked_transition.as_deref() != Some(blocked_key.as_str()) {
                                let blocked_event = RuntimeEvent {
                                    timestamp: now.clone(),
                                    level: "warning".to_string(),
                                    stage: "BLOCKED".to_string(),
                                    agent: "policy-gate".to_string(),
                                    workdir: workdir_string.clone(),
                                    work_id: active_task.work_id.clone(),
                                    operating_mode: operating_mode.clone(),
                                    risk_level: RISK_LEVEL_HIGH.to_string(),
                                    policy_hash: policy_hash.clone(),
                                    title: Some(active_task.title.clone()),
                                    message: format!(
                                        "approval required for transition {}. validate approval first.",
                                        transition_key
                                    ),
                                    source: Some("approval-gate".to_string()),
                                };

                                if let Some(processed) = runtime_state.processed_events.as_mut() {
                                    *processed += 1;
                                }
                                runtime_state.updated_at = now.clone();

                                recent_events.insert(0, blocked_event.clone());
                                recent_events.truncate(20);

                                let live_state = LiveStateFile {
                                    active_task: Some(active_task.clone()),
                                    last_event: Some(blocked_event.clone()),
                                    recent_events: recent_events.clone(),
                                };

                                let _ = args.repository.append_event(&args.paths, &blocked_event).await;
                                let _ = args.repository.write_runtime_state(&args.paths, &runtime_state).await;
                                let _ = args.repository.write_live_state(&args.paths, &live_state).await;
                                let _ = append_metrics_event(
                                    &args.paths,
                                    json!({
                                        "eventType": "approval.blocked",
                                        "timestamp": blocked_event.timestamp,
                                        "workdir": blocked_event.workdir,
                                        "workId": blocked_event.work_id,
                                        "operatingMode": blocked_event.operating_mode,
                                        "riskLevel": blocked_event.risk_level,
                                        "policyHash": blocked_event.policy_hash,
                                        "transitionKey": transition_key,
                                        "fromStage": from_stage,
                                        "toStage": stage,
                                    }),
                                    args.config.metrics_max_entries,
                                )
                                .await;

                                let log_line = format!(
                                    "[{}] [{}] {}",
                                    blocked_event.timestamp, blocked_event.agent, blocked_event.message
                                );
                                push_stdout(&args.logs, log_line.clone()).await;
                                push_log_message(&args.push_tx, &workdir_string, "stdout", &log_line);
                                push_snapshot(
                                    &args.push_tx,
                                    &workdir_string,
                                    &args.repository,
                                    &args.paths,
                                    &args.logs,
                                    true,
                                )
                                .await;
                            }

                            last_blocked_transition = Some(blocked_key);
                            continue;
                        }

                        last_blocked_transition = None;
                    }
                }

                let settings = match args.repository.read_user_agents().await {
                    Ok(value) => value,
                    Err(err) => {
                        let error_line = format!("agent roster read error: {}", err);
                        push_stderr(&args.logs, error_line.clone()).await;
                        push_log_message(&args.push_tx, &workdir_string, "stderr", &error_line);
                        continue;
                    }
                };
                let mut agents = settings
                    .workdirs
                    .get(workdir_string.as_str())
                    .cloned()
                    .unwrap_or_default();
                if agents.is_empty() {
                    let blocked_key = "SYSTEM::AGENT_ROUTING";
                    if last_blocked_transition.as_deref() != Some(blocked_key) {
                        let blocked_event = RuntimeEvent {
                            timestamp: now.clone(),
                            level: "warning".to_string(),
                            stage: "BLOCKED".to_string(),
                            agent: "policy-gate".to_string(),
                            workdir: workdir_string.clone(),
                            work_id: active_task.work_id.clone(),
                            operating_mode: operating_mode.clone(),
                            risk_level: RISK_LEVEL_HIGH.to_string(),
                            policy_hash: policy_hash.clone(),
                            title: Some(active_task.title.clone()),
                            message:
                                "no registered agents found for this workdir. register agents first."
                                    .to_string(),
                            source: Some("agent-routing".to_string()),
                        };

                        if let Some(processed) = runtime_state.processed_events.as_mut() {
                            *processed += 1;
                        }
                        runtime_state.updated_at = now.clone();

                        recent_events.insert(0, blocked_event.clone());
                        recent_events.truncate(20);

                        let live_state = LiveStateFile {
                            active_task: Some(active_task.clone()),
                            last_event: Some(blocked_event.clone()),
                            recent_events: recent_events.clone(),
                        };

                        let _ = args.repository.append_event(&args.paths, &blocked_event).await;
                        let _ = args.repository.write_runtime_state(&args.paths, &runtime_state).await;
                        let _ = args.repository.write_live_state(&args.paths, &live_state).await;
                        let _ = append_metrics_event(
                            &args.paths,
                            json!({
                                "eventType": "agent-routing.blocked",
                                "timestamp": blocked_event.timestamp,
                                "workdir": blocked_event.workdir,
                                "workId": blocked_event.work_id,
                                "operatingMode": blocked_event.operating_mode,
                                "riskLevel": blocked_event.risk_level,
                                "policyHash": blocked_event.policy_hash,
                                "stage": stage,
                                "reason": blocked_event.message,
                            }),
                            args.config.metrics_max_entries,
                        )
                        .await;

                        let log_line = format!(
                            "[{}] [{}] {}",
                            blocked_event.timestamp, blocked_event.agent, blocked_event.message
                        );
                        push_stdout(&args.logs, log_line.clone()).await;
                        push_log_message(&args.push_tx, &workdir_string, "stdout", &log_line);
                        push_snapshot(
                            &args.push_tx,
                            &workdir_string,
                            &args.repository,
                            &args.paths,
                            &args.logs,
                            true,
                        )
                        .await;
                    }
                    last_blocked_transition = Some(blocked_key.to_string());
                    continue;
                }
                if let Err(reason) = validate_task_required_structured_fields(active_task) {
                    let blocked_key = format!("{}::{}::DIRECTIVE_FIELDS", active_task.work_id, stage);
                    if last_blocked_transition.as_deref() != Some(blocked_key.as_str()) {
                        let blocked_event = RuntimeEvent {
                            timestamp: now.clone(),
                            level: "warning".to_string(),
                            stage: "BLOCKED".to_string(),
                            agent: "directive-validator".to_string(),
                            workdir: workdir_string.clone(),
                            work_id: active_task.work_id.clone(),
                            operating_mode: operating_mode.clone(),
                            risk_level: normalize_task_risk(active_task),
                            policy_hash: policy_hash.clone(),
                            title: Some(active_task.title.clone()),
                            message: format!(
                                "{} 실행 차단: {} (간단 모드에서 scope/검증 초안을 다시 생성해 주세요.)",
                                stage, reason
                            ),
                            source: Some("directive.structured-fields".to_string()),
                        };
                        active_task.status = "blocked".to_string();

                        if let Some(processed) = runtime_state.processed_events.as_mut() {
                            *processed += 1;
                        }
                        runtime_state.updated_at = blocked_event.timestamp.clone();
                        recent_events.insert(0, blocked_event.clone());
                        recent_events.truncate(20);

                        let live_state = LiveStateFile {
                            active_task: Some(active_task.clone()),
                            last_event: Some(blocked_event.clone()),
                            recent_events: recent_events.clone(),
                        };

                        let _ = args.repository.append_event(&args.paths, &blocked_event).await;
                        let _ = args
                            .repository
                            .write_runtime_state(&args.paths, &runtime_state)
                            .await;
                        let _ = args.repository.write_live_state(&args.paths, &live_state).await;
                        let _ = append_metrics_event(
                            &args.paths,
                            json!({
                                "eventType": "stage.execution.blocked",
                                "timestamp": blocked_event.timestamp,
                                "workdir": blocked_event.workdir,
                                "workId": blocked_event.work_id,
                                "stage": stage,
                                "failureKind": "DirectiveFieldMissing",
                                "reason": blocked_event.message,
                            }),
                            args.config.metrics_max_entries,
                        )
                        .await;
                    }

                    last_blocked_transition = Some(blocked_key);
                    stage_index = 0;
                    task_index = find_next_runnable_task_index(&tasks, task_index + 1)
                        .unwrap_or(tasks.len());
                    let _ = write_tasks_with_merge(&args.repository, &args.paths, &tasks).await;
                    continue;
                }

                // WORK 단계 시작 전, chief execution-plan.md 에 명시된 Workstream Owner role 중
                // 미등록된 에이전트를 knowledge-base role doc (없으면 template) 기반으로 자동 생성한다.
                let mut required_work_roles = HashSet::<String>::new();
                if stage == "WORK" {
                    required_work_roles = workstream_agent::ensure_work_agents_from_plan(
                        &args.paths,
                        &active_task.work_id,
                        &mut agents,
                        &workdir_string,
                        &args.push_tx,
                        &*args.repository,
                    )
                    .await;
                }

                let reports_to_map = build_effective_reports_to_map(&agents);
                let org_level_by_id: HashMap<String, String> = agents
                    .iter()
                    .map(|agent| (agent.id.clone(), agent.org_level.clone()))
                    .collect();
                let effective_member_score_policy = match read_policy_override(&args.paths).await {
                    Ok(Some(policy)) => sanitize_member_score_policy(policy),
                    Ok(None) => {
                        sanitize_member_score_policy(runtime_member_score_policy_from_config(
                            &args.config,
                        ))
                    }
                    Err(err) => {
                        let warning_line = format!(
                            "member score policy override load 실패, 기본값 사용: {}",
                            err
                        );
                        push_stderr(&args.logs, warning_line.clone()).await;
                        push_log_message(&args.push_tx, &workdir_string, "stderr", &warning_line);
                        sanitize_member_score_policy(runtime_member_score_policy_from_config(
                            &args.config,
                        ))
                    }
                };
                // Phase 7: 경험 기반 멤버 보너스 계산 (WORK 단계 라우팅에만 실질 효과)
                let experience_bonus_by_agent_id: HashMap<String, i32> = {
                    let member_ids: Vec<String> = agents
                        .iter()
                        .filter(|a| matches!(a.org_level.as_str(), "worker" | "member" | "lead"))
                        .map(|a| a.id.clone())
                        .collect();
                    if member_ids.is_empty() {
                        HashMap::new()
                    } else {
                        let summaries = experience_store::summarize_agent_experience(
                            &args.workdir,
                            &member_ids,
                            20,
                        )
                        .await;
                        summaries
                            .into_iter()
                            .map(|(id, summary)| (id, summary.experience_score))
                            .collect()
                    }
                };
                // Phase 52: 전문성 기반 에이전트 우선 배정
                let expertise_bonus_by_agent_id = {
                    let expertise = experience_store::load_agent_expertise(&args.workdir).await;
                    organization_routing::compute_expertise_bonus_by_agent_id(
                        &active_task.target_files,
                        &expertise,
                    )
                };
                let routing_policy = WorkRoutingPolicy {
                    multi_target_files_threshold: args.config.work_multi_target_files_threshold,
                    multi_domain_threshold: args.config.work_multi_domain_threshold,
                    multi_required_roles_threshold: args
                        .config
                        .work_multi_required_roles_threshold,
                    multi_low_risk_member_limit: args.config.work_multi_low_risk_member_limit,
                    multi_high_risk_member_limit: args.config.work_multi_high_risk_member_limit,
                    scoring: WorkMemberScoringPolicy {
                        base_implementation_profile_bonus: effective_member_score_policy
                            .base_implementation_profile_bonus,
                        backend_match_bonus: effective_member_score_policy.backend_match_bonus,
                        backend_fallback_bonus: effective_member_score_policy.backend_fallback_bonus,
                        rag_match_bonus: effective_member_score_policy.rag_match_bonus,
                        rag_fallback_bonus: effective_member_score_policy.rag_fallback_bonus,
                        frontend_match_bonus: effective_member_score_policy.frontend_match_bonus,
                        frontend_fallback_bonus: effective_member_score_policy
                            .frontend_fallback_bonus,
                        quality_match_bonus: effective_member_score_policy.quality_match_bonus,
                        quality_fallback_bonus: effective_member_score_policy
                            .quality_fallback_bonus,
                        high_risk_bonus: effective_member_score_policy.high_risk_bonus,
                    },
                    experience_bonus_by_agent_id,
                    expertise_bonus_by_agent_id,
                };
                let selected_agents = match resolve_stage_executors(
                    stage,
                    active_task,
                    &agents,
                    &reports_to_map,
                    &org_level_by_id,
                    if stage == "WORK" && !required_work_roles.is_empty() {
                        Some(&required_work_roles)
                    } else {
                        None
                    },
                    routing_policy.clone(),
                ) {
                    Ok(value) => value,
                    Err(err) => {
                        let error_line = format!("stage resolve error: {}", err);
                        push_stderr(&args.logs, error_line.clone()).await;
                        push_log_message(&args.push_tx, &workdir_string, "stderr", &error_line);
                        continue;
                    }
                };
                let execution_settings = match args.repository.read_user_settings().await {
                    Ok(value) => normalize_runtime_user_settings(value).execution,
                    Err(err) => {
                        let error_line = format!(
                            "execution settings read error (fallback to default): {}",
                            err
                        );
                        push_stderr(&args.logs, error_line.clone()).await;
                        push_log_message(&args.push_tx, &workdir_string, "stderr", &error_line);
                        RuntimeExecutionSettings::default()
                    }
                };

                transition_task_status(active_task, stage);
                // 단계 전환 즉시 디스크에 반영 — 장시간 실행 중에도 queue.json이 현재 단계를 보여준다
                // tasks 전체를 borrow하지 않고 active_task만 clone → write_tasks_with_merge가 나머지와 merge
                {
                    let updated = active_task.clone();
                    let _ = write_tasks_with_merge(&args.repository, &args.paths, &[updated]).await;
                }
                let auto_exec_context = if should_auto_execute_stage(stage) {
                    Some((
                        active_task.clone(),
                        selected_agents.clone(),
                        stage.to_string(),
                        operating_mode.clone(),
                        policy_hash.clone(),
                    ))
                } else {
                    None
                };

                for selected_agent in &selected_agents {
                    let agent = selected_agent.id.clone();
                    let role = selected_agent.org_level.clone();
                    let mut message = default_stage_message(active_task, stage);
                    let mut source = Some("template".to_string());
                    let rag_stage_context = RagStageContext {
                        rag_engine_root: args.config.rag_engine_root.as_ref(),
                        workdir: &args.workdir,
                        company_dir: &args.paths.company_dir,
                        stage,
                        role: &role,
                        task: active_task,
                    };

                    if args.llm.is_enabled() {
                        let dod_summary = active_task.dod.join(", ");
                        let guideline_excerpt = build_llm_guideline_excerpt_with_rag(
                            &args.guideline_content,
                            &rag_stage_context,
                            &mut rag_context_cache,
                        )
                        .await;
                        let llm_input = LlmGenerationInput {
                            guideline_excerpt,
                            stage: stage.to_string(),
                            agent: agent.clone(),
                            role: role.clone(),
                            workdir: workdir_string.clone(),
                            operating_mode: operating_mode.clone(),
                            risk_level: RISK_LEVEL_UNKNOWN.to_string(),
                            policy_hash: policy_hash.clone(),
                            stage_intent: stage_prompt(stage).to_string(),
                            work_id: active_task.work_id.clone(),
                            title: active_task.title.clone(),
                            dod_summary,
                            role_prompt: role_prompt(&role).to_string(),
                            role_prompt_version: ROLE_PROMPT_VERSION.to_string(),
                        };

                        match args.llm.generate_stage_message(llm_input).await {
                            Ok(Some(llm_message)) => {
                                message = llm_message;
                                source = Some("llm".to_string());
                            }
                            Ok(None) => {}
                            Err(err) => {
                                let error_line = format!("llm error: {}", err);
                                push_stderr(&args.logs, error_line.clone()).await;
                                push_log_message(
                                    &args.push_tx,
                                    &workdir_string,
                                    "stderr",
                                    &error_line,
                                );
                            }
                        }
                    } else {
                        let (template_with_rag, used_rag) = build_template_stage_message_with_rag(
                            &message,
                            &rag_stage_context,
                            &mut rag_context_cache,
                        )
                        .await;
                        message = template_with_rag;
                        if used_rag {
                            source = Some("template+rag".to_string());
                        }
                    }

                    let event = RuntimeEvent {
                        timestamp: now.clone(),
                        level: stage_level(stage).to_string(),
                        stage: stage.to_string(),
                        agent: agent.clone(),
                        workdir: workdir_string.clone(),
                        work_id: active_task.work_id.clone(),
                        operating_mode: operating_mode.clone(),
                        risk_level: normalize_task_risk(active_task),
                        policy_hash: policy_hash.clone(),
                        title: Some(active_task.title.clone()),
                        message,
                        source,
                    };

                    if let Some(processed) = runtime_state.processed_events.as_mut() {
                        *processed += 1;
                    }
                    runtime_state.updated_at = now.clone();

                    recent_events.insert(0, event.clone());
                    recent_events.truncate(20);

                    let live_state = LiveStateFile {
                        active_task: Some(active_task.clone()),
                        last_event: Some(event.clone()),
                        recent_events: recent_events.clone(),
                    };

                    let _ = args.repository.append_event(&args.paths, &event).await;
                    let _ = args.repository.write_runtime_state(&args.paths, &runtime_state).await;
                    let _ = args.repository.write_live_state(&args.paths, &live_state).await;

                    let log_line =
                        format!("[{}] [{}] {}", event.timestamp, event.agent, event.message);
                    push_stdout(&args.logs, log_line.clone()).await;
                    push_log_message(&args.push_tx, &workdir_string, "stdout", &log_line);
                    push_snapshot(
                        &args.push_tx,
                        &workdir_string,
                        &args.repository,
                        &args.paths,
                        &args.logs,
                        true,
                    )
                    .await;
                }
                if let Some((
                    task_snapshot,
                    selected_agents_snapshot,
                    stage_snapshot,
                    operating_mode_snapshot,
                    policy_hash_snapshot,
                )) = auto_exec_context
                {
                    let stage_execution_key = stage_snapshot.trim().to_uppercase();
                    let blocked_key = format!(
                        "{}::{}_EXECUTION",
                        active_task.work_id, stage_execution_key
                    );
                    let mut failed_agent_id: Option<String> = None;
                    let mut failed_reason: Option<String> = None;
                    let mut active_worktree_session =
                        pending_worktree_sessions.get(&task_snapshot.work_id).cloned();

                    // WORK/SOLO_EXECUTE 단계 시작 시 latest.log 초기화 (이번 사이클 출력만 보관)
                    if stage_execution_key == "WORK" || stage_execution_key == "SOLO_EXECUTE" {
                        if let Some(parent) = args.paths.latest_log_path.parent() {
                            let _ = tokio::fs::create_dir_all(parent).await;
                        }
                        let _ = tokio::fs::OpenOptions::new()
                            .write(true)
                            .truncate(true)
                            .create(true)
                            .open(&args.paths.latest_log_path)
                            .await;
                    }
                    let log_tail = if stage_execution_key == "WORK" || stage_execution_key == "SOLO_EXECUTE" {
                        Some(args.paths.latest_log_path.clone())
                    } else {
                        None
                    };
                    if failed_reason.is_none() && active_worktree_session.is_none() {
                        match recover_runtime_worktree_session(
                            &args.workdir,
                            &execution_settings.base_branch,
                            &task_snapshot.work_id,
                        )
                        .await
                        {
                            Ok(Some(session)) => {
                                let recovered_line = format!(
                                    "[{}] [worktree] recovered workId={} baseBranch={} branch={} path={}",
                                    Utc::now().to_rfc3339(),
                                    task_snapshot.work_id,
                                    session.base_branch,
                                    session.branch,
                                    session.path.to_string_lossy()
                                );
                                push_stdout(&args.logs, recovered_line.clone()).await;
                                push_log_message(
                                    &args.push_tx,
                                    &workdir_string,
                                    "stdout",
                                    &recovered_line,
                                );
                                pending_worktree_sessions
                                    .insert(task_snapshot.work_id.clone(), session.clone());
                                active_worktree_session = Some(session);
                            }
                            Ok(None) => {
                                match prepare_runtime_worktree(
                                    &args.workdir,
                                    &execution_settings.base_branch,
                                    &task_snapshot.work_id,
                                )
                                .await
                                {
                                    Ok(session) => {
                                        let prepared_line = format!(
                                            "[{}] [worktree] prepared workId={} baseBranch={} branch={} path={} stage={}",
                                            Utc::now().to_rfc3339(),
                                            task_snapshot.work_id,
                                            session.base_branch,
                                            session.branch,
                                            session.path.to_string_lossy(),
                                            stage_execution_key
                                        );
                                        push_stdout(&args.logs, prepared_line.clone()).await;
                                        push_log_message(
                                            &args.push_tx,
                                            &workdir_string,
                                            "stdout",
                                            &prepared_line,
                                        );
                                        pending_worktree_sessions
                                            .insert(task_snapshot.work_id.clone(), session.clone());
                                        active_worktree_session = Some(session);
                                    }
                                    Err(error) => {
                                        failed_agent_id = selected_agents_snapshot
                                            .first()
                                            .map(|agent| agent.id.clone());
                                        failed_reason = Some(format!(
                                            "{} 단계 task worktree 준비 실패(baseBranch={}): {}",
                                            stage_execution_key, execution_settings.base_branch, error
                                        ));
                                    }
                                }
                            }
                            Err(error) => {
                                failed_agent_id = selected_agents_snapshot
                                    .first()
                                    .map(|agent| agent.id.clone());
                                failed_reason = Some(format!(
                                    "{} 단계 task worktree 복구 실패(workId={}): {}",
                                    stage_execution_key, task_snapshot.work_id, error
                                ));
                            }
                        }
                    }
                    let execution_workdir_path =
                        active_worktree_session.as_ref().map(|session| session.path.as_path());
                    let execution_git_root = execution_workdir_path.unwrap_or(args.workdir.as_path());

                    if failed_reason.is_none()
                        && stage_execution_key == "WORK"
                        && selected_agents_snapshot.len() > 1
                    {
                        let pre_worktree_snapshot =
                            if let Some(paths) = read_git_changed_paths(execution_git_root).await {
                                let fingerprints =
                                    read_git_changed_path_fingerprints(execution_git_root, &paths)
                                        .await;
                                Some((paths, fingerprints))
                            } else {
                                None
                            };
                        let pre_head_commit_snapshot = read_git_head_commit(execution_git_root).await;
                        let pre_output_artifact_snapshot = read_work_output_artifact_fingerprints(
                            &args.workdir,
                            &task_snapshot.work_id,
                        )
                        .await;
                        let work_plan = build_work_execution_plan(
                            &selected_agents_snapshot,
                            &task_snapshot,
                            routing_policy,
                        );
                        let plan_summary = summarize_work_execution_plan(&work_plan);
                        let orchestrator_line = format!(
                            "[{}] [work-orchestrator] {} {}",
                            Utc::now().to_rfc3339(),
                            task_snapshot.work_id,
                            plan_summary
                        );
                        push_stdout(&args.logs, orchestrator_line.clone()).await;
                        push_log_message(
                            &args.push_tx,
                            &workdir_string,
                            "stdout",
                            &orchestrator_line,
                        );

                        // Phase R6: Cross-Agent Reasoning Debate
                        // multi-agent path + members 존재 시, chief reasoning과 plan context를 비교
                        if !work_plan.workers.is_empty() {
                            let chief_id = selected_agents_snapshot
                                .first()
                                .map(|a| a.id.clone())
                                .unwrap_or_default();
                            let chief_reasoning_path = args.workdir
                                .join(".agentCompany")
                                .join("work")
                                .join(&task_snapshot.work_id)
                                .join("plan")
                                .join(&chief_id)
                                .join("reasoning-trace.md");
                            let chief_reasoning = tokio::fs::read_to_string(&chief_reasoning_path)
                                .await
                                .unwrap_or_default();
                            if !chief_reasoning.trim().is_empty() {
                                if let Some(debate_result) = reasoning_engine::execute_reasoning_debate(
                                    &chief_reasoning,
                                    &plan_summary,
                                    &task_snapshot,
                                    &execution_settings,
                                ).await {
                                    push_agent_stream_message(
                                        &args.push_tx,
                                        &workdir_string,
                                        &chief_id,
                                        "reasoning-debate",
                                        "system",
                                        format!(
                                            "[Phase R6] Cross-Agent Debate: confidence={}, disagreements={}, provider={}",
                                            debate_result.final_confidence,
                                            debate_result.disagreement_areas.len(),
                                            debate_result.provider_used,
                                        ),
                                    );
                                    // debate 결과를 debate-summary.md로 저장
                                    let debate_path = args.workdir
                                        .join(".agentCompany")
                                        .join("work")
                                        .join(&task_snapshot.work_id)
                                        .join("debate-summary.md");
                                    let _ = tokio::fs::write(&debate_path, &debate_result.debate_summary).await;
                                }
                            }
                        }

                        if let Some(lead_agent) = work_plan.lead.clone() {
                            push_agent_stream_message(
                                &args.push_tx,
                                &workdir_string,
                                &lead_agent.id,
                                "work-orchestrator",
                                "system",
                                format!(
                                    "WORK 선행 계획 단계 시작: lead={}({})",
                                    lead_agent.display_name, lead_agent.role_name
                                ),
                            );
                            let lead_outcome = auto_stage_executor::execute_auto_stage_command(
                                &args.push_tx,
                                &args.execution_state,
                                &args.paths,
                                &args.workdir,
                                args.config.rag_engine_root.as_ref(),
                                execution_workdir_path,
                                &task_snapshot,
                                &stage_snapshot,
                                &lead_agent,
                                &operating_mode_snapshot,
                                &policy_hash_snapshot,
                                &execution_settings,
                                args.config.metrics_max_entries,
                                args.config.work_target_file_hit_ratio_threshold,
                                false,
                                log_tail.clone(),
                            )
                            .await;
                            if !lead_outcome.is_success() {
                                failed_agent_id = Some(lead_agent.id.clone());
                                failed_reason = Some(
                                    lead_outcome
                                        .message()
                                        .unwrap_or("원인을 확인할 수 없습니다.")
                                        .to_string(),
                                );
                            }
                        }

                        if failed_reason.is_none() && !work_plan.workers.is_empty() {
                            let mut member_sessions: Vec<(
                                RuntimeUserAgent,
                                auto_stage_executor::RuntimeWorktreeSession,
                            )> = Vec::new();
                            if let Some(integration_session) = active_worktree_session.clone() {
                                let integration_worktree_path = integration_session.path.clone();
                                let integration_branch = integration_session.branch.clone();

                                let lead_checkpoint_message = format!(
                                    "work({}): lead orchestration checkpoint",
                                    task_snapshot.work_id
                                );
                                match checkpoint_runtime_worktree_commit(
                                    integration_worktree_path.as_path(),
                                    &lead_checkpoint_message,
                                )
                                .await
                                {
                                    Ok(Some(commit)) => {
                                        let checkpoint_line = format!(
                                            "[{}] [work-orchestrator] lead checkpoint committed workId={} commit={}",
                                            Utc::now().to_rfc3339(),
                                            task_snapshot.work_id,
                                            commit
                                        );
                                        push_stdout(&args.logs, checkpoint_line.clone()).await;
                                        push_log_message(
                                            &args.push_tx,
                                            &workdir_string,
                                            "stdout",
                                            &checkpoint_line,
                                        );
                                    }
                                    Ok(None) => {}
                                    Err(error) => {
                                        failed_agent_id = work_plan
                                            .lead
                                            .as_ref()
                                            .map(|agent| agent.id.clone())
                                            .or_else(|| {
                                                work_plan.workers.first().map(|agent| agent.id.clone())
                                            });
                                        failed_reason = Some(format!(
                                            "WORK 리드 체크포인트 커밋 실패: {}",
                                            error
                                        ));
                                    }
                                }

                                if failed_reason.is_none() {
                                    let member_total = work_plan.workers.len();
                                    for (member_index, member_agent) in
                                        work_plan.workers.iter().enumerate()
                                    {
                                        let member_worktree_key = format!(
                                            "{}-member-{:02}-{}",
                                            task_snapshot.work_id,
                                            member_index + 1,
                                            member_agent.id
                                        );
                                        match prepare_runtime_worktree(
                                            &args.workdir,
                                            &integration_branch,
                                            &member_worktree_key,
                                        )
                                        .await
                                        {
                                            Ok(member_session) => {
                                                let prepared_line = format!(
                                                    "[{}] [work-orchestrator] member worktree prepared workId={} member={} index={}/{} branch={} path={}",
                                                    Utc::now().to_rfc3339(),
                                                    task_snapshot.work_id,
                                                    member_agent.id,
                                                    member_index + 1,
                                                    member_total,
                                                    member_session.branch,
                                                    member_session.path.to_string_lossy()
                                                );
                                                push_stdout(&args.logs, prepared_line.clone()).await;
                                                push_log_message(
                                                    &args.push_tx,
                                                    &workdir_string,
                                                    "stdout",
                                                    &prepared_line,
                                                );
                                                member_sessions
                                                    .push((member_agent.clone(), member_session));
                                            }
                                            Err(error) => {
                                                failed_agent_id = Some(member_agent.id.clone());
                                                failed_reason = Some(format!(
                                                    "WORK 멤버 worktree 준비 실패(member={}): {}",
                                                    member_agent.id, error
                                                ));
                                                break;
                                            }
                                        }
                                    }
                                }

                                if failed_reason.is_none() && !member_sessions.is_empty() {
                                    let member_parallel_limit =
                                        resolve_work_member_parallel_limit(member_sessions.len());
                                    let parallel_line = format!(
                                        "[{}] [work-orchestrator] {} member 병렬 실행 시작: {}명 (limit={})",
                                        Utc::now().to_rfc3339(),
                                        task_snapshot.work_id,
                                        member_sessions.len(),
                                        member_parallel_limit
                                    );
                                    push_stdout(&args.logs, parallel_line.clone()).await;
                                    push_log_message(
                                        &args.push_tx,
                                        &workdir_string,
                                        "stdout",
                                        &parallel_line,
                                    );

                                    for batch in member_sessions.chunks(member_parallel_limit) {
                                        if failed_reason.is_some() {
                                            break;
                                        }

                                        let member_results = join_all(
                                            batch.iter().map(|(member_agent, member_session)| async {
                                                push_agent_stream_message(
                                                    &args.push_tx,
                                                    &workdir_string,
                                                    &member_agent.id,
                                                    "work-orchestrator",
                                                    "system",
                                                    format!(
                                                        "WORK 병렬 실행 시작: member={}({})",
                                                        member_agent.display_name,
                                                        member_agent.role_name
                                                    ),
                                                );
                                                let member_outcome =
                                                    auto_stage_executor::execute_auto_stage_command(
                                                        &args.push_tx,
                                                        &args.execution_state,
                                                        &args.paths,
                                                        &args.workdir,
                                                        args.config.rag_engine_root.as_ref(),
                                                        Some(member_session.path.as_path()),
                                                        &task_snapshot,
                                                        &stage_snapshot,
                                                        member_agent,
                                                        &operating_mode_snapshot,
                                                        &policy_hash_snapshot,
                                                        &execution_settings,
                                                        args.config.metrics_max_entries,
                                                        args.config
                                                            .work_target_file_hit_ratio_threshold,
                                                        false,
                                                        log_tail.clone(),
                                                    )
                                                    .await;
                                                (
                                                    member_agent.clone(),
                                                    member_session.clone(),
                                                    member_outcome,
                                                )
                                            }),
                                        )
                                        .await;

                                        for (member_agent, member_session, member_outcome) in
                                            member_results
                                        {
                                            if failed_reason.is_some() {
                                                break;
                                            }

                                            if !member_outcome.is_success() {
                                                failed_agent_id = Some(member_agent.id.clone());
                                                failed_reason = Some(
                                                    member_outcome
                                                        .message()
                                                        .unwrap_or("원인을 확인할 수 없습니다.")
                                                        .to_string(),
                                                );
                                                break;
                                            }

                                            let member_checkpoint_message = format!(
                                                "work({}): member {} checkpoint",
                                                task_snapshot.work_id, member_agent.id
                                            );
                                            let member_commit =
                                                match checkpoint_runtime_worktree_commit(
                                                    member_session.path.as_path(),
                                                    &member_checkpoint_message,
                                                )
                                                .await
                                                {
                                                    Ok(commit) => commit,
                                                    Err(error) => {
                                                        failed_agent_id = Some(member_agent.id.clone());
                                                        failed_reason = Some(format!(
                                                            "WORK 멤버 체크포인트 커밋 실패(member={}): {}",
                                                            member_agent.id, error
                                                        ));
                                                        break;
                                                    }
                                                };

                                            let Some(member_commit) = member_commit else {
                                                let no_change_line = format!(
                                                    "[{}] [work-orchestrator] member 결과 skip(변경 없음) workId={} member={}",
                                                    Utc::now().to_rfc3339(),
                                                    task_snapshot.work_id,
                                                    member_agent.id
                                                );
                                                push_stdout(&args.logs, no_change_line.clone()).await;
                                                push_log_message(
                                                    &args.push_tx,
                                                    &workdir_string,
                                                    "stdout",
                                                    &no_change_line,
                                                );
                                                continue;
                                            };

                                            match merge_runtime_branch_into_worktree(
                                                integration_worktree_path.as_path(),
                                                &member_session.branch,
                                            )
                                            .await
                                            {
                                                Ok(merged_commit) => {
                                                    let merged_line = format!(
                                                        "[{}] [work-orchestrator] member 결과 병합 완료 workId={} member={} memberCommit={} mergedHead={}",
                                                        Utc::now().to_rfc3339(),
                                                        task_snapshot.work_id,
                                                        member_agent.id,
                                                        member_commit,
                                                        merged_commit
                                                    );
                                                    push_stdout(&args.logs, merged_line.clone()).await;
                                                    push_log_message(
                                                        &args.push_tx,
                                                        &workdir_string,
                                                        "stdout",
                                                        &merged_line,
                                                    );
                                                }
                                                Err(error) => {
                                                    failed_agent_id = Some(member_agent.id.clone());
                                                    failed_reason = Some(format!(
                                                        "WORK 멤버 결과 병합 실패(member={}): {}",
                                                        member_agent.id, error
                                                    ));
                                                    break;
                                                }
                                            }
                                        }
                                    }
                                }
                            } else {
                                failed_agent_id = work_plan
                                    .lead
                                    .as_ref()
                                    .map(|agent| agent.id.clone())
                                    .or_else(|| work_plan.workers.first().map(|agent| agent.id.clone()));
                                failed_reason = Some(
                                    "WORK 병렬 실행에 필요한 통합 worktree 세션을 찾지 못했습니다."
                                        .to_string(),
                                );
                            }

                            for (member_agent, member_session) in member_sessions {
                                if let Err(cleanup_error) =
                                    cleanup_runtime_worktree(&args.workdir, &member_session).await
                                {
                                    let cleanup_line = format!(
                                        "member worktree 정리 경고(workId={} member={}): {}",
                                        task_snapshot.work_id, member_agent.id, cleanup_error
                                    );
                                    push_stderr(&args.logs, cleanup_line.clone()).await;
                                    push_log_message(
                                        &args.push_tx,
                                        &workdir_string,
                                        "stderr",
                                        &cleanup_line,
                                    );
                                }
                            }
                        }

                        if failed_reason.is_none()
                            && work_plan.lead.is_none()
                            && work_plan.workers.is_empty()
                            && let Some(fallback_agent) = selected_agents_snapshot.first().cloned()
                        {
                            let fallback_outcome = auto_stage_executor::execute_auto_stage_command(
                                &args.push_tx,
                                &args.execution_state,
                                &args.paths,
                                &args.workdir,
                                args.config.rag_engine_root.as_ref(),
                                execution_workdir_path,
                                &task_snapshot,
                                &stage_snapshot,
                                &fallback_agent,
                                &operating_mode_snapshot,
                                &policy_hash_snapshot,
                                &execution_settings,
                                args.config.metrics_max_entries,
                                args.config.work_target_file_hit_ratio_threshold,
                                false,
                                log_tail.clone(),
                            )
                            .await;
                            if !fallback_outcome.is_success() {
                                failed_agent_id = Some(fallback_agent.id.clone());
                                failed_reason = Some(
                                    fallback_outcome
                                        .message()
                                        .unwrap_or("원인을 확인할 수 없습니다.")
                                        .to_string(),
                                );
                            }
                        }

                        if failed_reason.is_none() {
                            let post_output_artifact_snapshot = read_work_output_artifact_fingerprints(
                                &args.workdir,
                                &task_snapshot.work_id,
                            )
                            .await;
                            let post_head_commit_snapshot =
                                read_git_head_commit(execution_git_root).await;
                            let (
                                committed_source_paths,
                                committed_artifact_paths,
                                committed_runtime_internal_paths,
                            ) = classify_committed_work_changes(
                                execution_git_root,
                                pre_head_commit_snapshot.as_deref(),
                                post_head_commit_snapshot.as_deref(),
                                &active_task.work_id,
                            )
                            .await;
                            let output_artifact_changes = classify_changed_paths_by_fingerprints(
                                &pre_output_artifact_snapshot,
                                &post_output_artifact_snapshot,
                            );
                            if let (Some((before_paths, before_fingerprints)), Some(after_paths)) = (
                                pre_worktree_snapshot,
                                read_git_changed_paths(execution_git_root).await,
                            ) {
                                let (
                                    new_source_paths,
                                    new_artifact_paths,
                                    new_runtime_internal_paths,
                                ) = classify_new_work_changes_with_fingerprints(
                                    execution_git_root,
                                    &before_paths,
                                    &after_paths,
                                    &before_fingerprints,
                                    &active_task.work_id,
                                )
                                .await;
                                let mut merged_source_paths =
                                    new_source_paths.into_iter().collect::<HashSet<_>>();
                                merged_source_paths.extend(committed_source_paths.iter().cloned());
                                let mut merged_source_paths =
                                    merged_source_paths.into_iter().collect::<Vec<_>>();
                                merged_source_paths.sort();
                                let mut merged_artifact_paths =
                                    new_artifact_paths.into_iter().collect::<HashSet<_>>();
                                merged_artifact_paths
                                    .extend(committed_artifact_paths.iter().cloned());
                                merged_artifact_paths
                                    .extend(output_artifact_changes.iter().cloned());
                                let mut merged_artifact_paths =
                                    merged_artifact_paths.into_iter().collect::<Vec<_>>();
                                merged_artifact_paths.sort();
                                let mut merged_runtime_internal_paths =
                                    new_runtime_internal_paths.into_iter().collect::<HashSet<_>>();
                                merged_runtime_internal_paths
                                    .extend(committed_runtime_internal_paths.iter().cloned());
                                let mut merged_runtime_internal_paths = merged_runtime_internal_paths
                                    .into_iter()
                                    .collect::<Vec<_>>();
                                merged_runtime_internal_paths.sort();

                                if merged_source_paths.is_empty() {
                                    let runtime_summary =
                                        summarize_paths(&merged_runtime_internal_paths, 6);
                                    let artifact_summary =
                                        summarize_paths(&merged_artifact_paths, 8);
                                    for agent in &selected_agents_snapshot {
                                        push_agent_stream_message(
                                            &args.push_tx,
                                            &workdir_string,
                                            &agent.id,
                                            "work-change-verifier",
                                            "stderr",
                                            format!(
                                                "WORK 결과 반려(오케스트레이션): 프로젝트 소스 변경(.agentCompany/ 밖) 1개 이상이 필수입니다. output artifact changes={}, 신규 내부 상태 변경={}",
                                                artifact_summary, runtime_summary
                                            ),
                                        );
                                    }
                                    failed_agent_id = selected_agents_snapshot
                                        .first()
                                        .map(|agent| agent.id.clone());
                                    failed_reason = Some(format!(
                                        "프로젝트 소스 변경(.agentCompany/ 밖) 1개 이상이 필요합니다. output artifact changes={}, 신규 내부 상태 변경={}",
                                        artifact_summary, runtime_summary
                                    ));
                                } else {
                                    let forbidden_template_paths =
                                        collect_forbidden_template_source_paths(&merged_source_paths);
                                    if !forbidden_template_paths.is_empty() {
                                        let forbidden_summary =
                                            summarize_paths(&forbidden_template_paths, 8);
                                        for agent in &selected_agents_snapshot {
                                            push_agent_stream_message(
                                                &args.push_tx,
                                                &workdir_string,
                                                &agent.id,
                                                "work-change-verifier",
                                                "stderr",
                                                format!(
                                                    "WORK 결과 반려(오케스트레이션): 루트 템플릿 경로(knowledge-base/, rag-agent-core/)는 런타임 개발 대상이 아닙니다. 감지된 변경={}",
                                                    forbidden_summary
                                                ),
                                            );
                                        }
                                        failed_agent_id = selected_agents_snapshot
                                            .first()
                                            .map(|agent| agent.id.clone());
                                        failed_reason = Some(format!(
                                            "루트 템플릿 경로는 수정할 수 없습니다. outputDir 또는 .agentCompany/knowledge-base를 사용하세요. 감지된 변경={}",
                                            forbidden_summary
                                        ));
                                    } else {
                                        let out_of_scope_paths = collect_out_of_scope_source_paths(
                                            &merged_source_paths,
                                            &task_snapshot.target_files,
                                        );
                                        if !out_of_scope_paths.is_empty() {
                                            let out_of_scope_summary =
                                                summarize_paths(&out_of_scope_paths, 8);
                                            let scope_summary =
                                                summarize_paths(&task_snapshot.target_files, 8);
                                            if is_work_scope_violation_guard_enabled() {
                                                failed_agent_id = selected_agents_snapshot
                                                    .first()
                                                    .map(|agent| agent.id.clone());
                                                failed_reason = Some(format!(
                                                    "failureKind=ScopeViolation targetFiles 범위를 벗어난 변경 감지. outOfScope={} allowedScope={}",
                                                    out_of_scope_summary, scope_summary
                                                ));
                                                for agent in &selected_agents_snapshot {
                                                    push_agent_stream_message(
                                                        &args.push_tx,
                                                        &workdir_string,
                                                        &agent.id,
                                                        "work-scope-verifier",
                                                        "stderr",
                                                        format!(
                                                            "WORK 결과 반려(오케스트레이션): failureKind=ScopeViolation outOfScope={} allowedScope={}",
                                                            out_of_scope_summary, scope_summary
                                                        ),
                                                    );
                                                }
                                            } else {
                                                for agent in &selected_agents_snapshot {
                                                    push_agent_stream_message(
                                                        &args.push_tx,
                                                        &workdir_string,
                                                        &agent.id,
                                                        "work-scope-verifier",
                                                        "system",
                                                        format!(
                                                            "경고(오케스트레이션): targetFiles 범위 밖 변경 감지(outOfScope={}, allowedScope={}) — scope guard 비활성으로 계속 진행",
                                                            out_of_scope_summary, scope_summary
                                                        ),
                                                    );
                                                }
                                            }
                                        } else {
                                            let target_file_hit_ratio = compute_target_file_hit_ratio(
                                                &task_snapshot.target_files,
                                                &merged_source_paths,
                                            );
                                            let metric_agent = selected_agents_snapshot
                                                .first()
                                                .cloned()
                                                .or_else(|| work_plan.lead.clone())
                                                .or_else(|| work_plan.workers.first().cloned());
                                            if let Some(metric_agent) = metric_agent {
                                                let _ = reporting::append_work_file_accuracy_metric(
                                                    &args.paths,
                                                    &workdir_string,
                                                    &task_snapshot.work_id,
                                                    &metric_agent.id,
                                                    &metric_agent.org_level,
                                                    target_file_hit_ratio,
                                                    task_snapshot.target_files.len(),
                                                    merged_source_paths.len(),
                                                    args.config.metrics_max_entries,
                                                )
                                                .await;
                                            }
                                            if args.config.work_target_file_hit_ratio_threshold > 0.0
                                                && target_file_hit_ratio + f64::EPSILON
                                                    < args.config.work_target_file_hit_ratio_threshold
                                            {
                                                if is_work_target_coverage_guard_enabled() {
                                                    failed_agent_id = selected_agents_snapshot
                                                        .first()
                                                        .map(|agent| agent.id.clone());
                                                    failed_reason = Some(format!(
                                                        "failureKind=TargetFileCoverageLow targetFiles 적중률 미달. ratio={:.2} threshold={:.2}",
                                                        target_file_hit_ratio,
                                                        args.config.work_target_file_hit_ratio_threshold
                                                    ));
                                                    for agent in &selected_agents_snapshot {
                                                        push_agent_stream_message(
                                                            &args.push_tx,
                                                            &workdir_string,
                                                            &agent.id,
                                                            "work-coverage-verifier",
                                                            "stderr",
                                                            format!(
                                                                "WORK 결과 반려(오케스트레이션): failureKind=TargetFileCoverageLow ratio={:.2} threshold={:.2}",
                                                                target_file_hit_ratio,
                                                                args.config.work_target_file_hit_ratio_threshold
                                                            ),
                                                        );
                                                    }
                                                } else {
                                                    for agent in &selected_agents_snapshot {
                                                        push_agent_stream_message(
                                                            &args.push_tx,
                                                            &workdir_string,
                                                            &agent.id,
                                                            "work-coverage-verifier",
                                                            "system",
                                                            format!(
                                                                "경고(오케스트레이션): targetFiles 적중률 미달(ratio={:.2}, threshold={:.2}) — coverage guard 비활성으로 계속 진행",
                                                                target_file_hit_ratio,
                                                                args.config.work_target_file_hit_ratio_threshold
                                                            ),
                                                        );
                                                    }
                                                }
                                            }
                                            if failed_reason.is_none() {
                                                let verifier_agent = selected_agents_snapshot
                                                    .first()
                                                    .cloned()
                                                    .or_else(|| {
                                                        work_plan
                                                            .lead
                                                            .clone()
                                                            .or_else(|| {
                                                                work_plan.workers.first().cloned()
                                                            })
                                                    });
                                                if let Some(verifier_agent) = verifier_agent {
                                                    let verification_timeout_ms =
                                                        resolve_cli_timeout_ms(&execution_settings);
                                                    if let Err(reason) =
                                                        run_work_verification_commands(
                                                            &args.push_tx,
                                                            &workdir_string,
                                                            &verifier_agent,
                                                            "work-verification-gate",
                                                            execution_git_root,
                                                            &task_snapshot,
                                                            verification_timeout_ms,
                                                        )
                                                        .await
                                                    {
                                                        failed_agent_id =
                                                            Some(verifier_agent.id.clone());
                                                        failed_reason = Some(reason.clone());
                                                        for agent in &selected_agents_snapshot {
                                                            push_agent_stream_message(
                                                                &args.push_tx,
                                                                &workdir_string,
                                                                &agent.id,
                                                                "work-verification-gate",
                                                                "stderr",
                                                                format!(
                                                                    "WORK 결과 반려(오케스트레이션): {}",
                                                                    reason
                                                                ),
                                                            );
                                                        }
                                                    } else {
                                                        let summary =
                                                            summarize_paths(&merged_source_paths, 8);
                                                        for agent in &selected_agents_snapshot {
                                                            push_agent_stream_message(
                                                                &args.push_tx,
                                                                &workdir_string,
                                                                &agent.id,
                                                                "work-change-verifier",
                                                                "system",
                                                                format!(
                                                                    "WORK 소스 변경 확인(오케스트레이션): {}",
                                                                    summary
                                                                ),
                                                            );
                                                        }
                                                    }
                                                } else {
                                                    let summary =
                                                        summarize_paths(&merged_source_paths, 8);
                                                    for agent in &selected_agents_snapshot {
                                                        push_agent_stream_message(
                                                            &args.push_tx,
                                                            &workdir_string,
                                                            &agent.id,
                                                            "work-change-verifier",
                                                            "system",
                                                            format!(
                                                                "WORK 소스 변경 확인(오케스트레이션): {}",
                                                                summary
                                                            ),
                                                        );
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            } else {
                                let merged_source_paths =
                                    committed_source_paths.into_iter().collect::<HashSet<_>>();
                                let mut merged_source_paths =
                                    merged_source_paths.into_iter().collect::<Vec<_>>();
                                merged_source_paths.sort();
                                if merged_source_paths.is_empty() {
                                    let summary = summarize_paths(&output_artifact_changes, 8);
                                    failed_agent_id = selected_agents_snapshot
                                        .first()
                                        .map(|agent| agent.id.clone());
                                    failed_reason = Some(format!(
                                        "WORK는 프로젝트 소스 파일 변경이 필수지만 git 상태를 읽지 못했습니다. output artifact changes={}",
                                        summary
                                    ));
                                    for agent in &selected_agents_snapshot {
                                        push_agent_stream_message(
                                            &args.push_tx,
                                            &workdir_string,
                                            &agent.id,
                                            "work-change-verifier",
                                            "stderr",
                                            format!(
                                                "WORK 결과 반려(오케스트레이션): 소스 변경 검증에 필요한 git 상태를 읽지 못했습니다. output artifact changes={}",
                                                summary
                                            ),
                                        );
                                    }
                                } else {
                                    let forbidden_template_paths =
                                        collect_forbidden_template_source_paths(&merged_source_paths);
                                    if !forbidden_template_paths.is_empty() {
                                        let forbidden_summary =
                                            summarize_paths(&forbidden_template_paths, 8);
                                        failed_agent_id = selected_agents_snapshot
                                            .first()
                                            .map(|agent| agent.id.clone());
                                        failed_reason = Some(format!(
                                            "루트 템플릿 경로는 수정할 수 없습니다. outputDir 또는 .agentCompany/knowledge-base를 사용하세요. 감지된 변경={}",
                                            forbidden_summary
                                        ));
                                        for agent in &selected_agents_snapshot {
                                            push_agent_stream_message(
                                                &args.push_tx,
                                                &workdir_string,
                                                &agent.id,
                                                "work-change-verifier",
                                                "stderr",
                                                format!(
                                                    "WORK 결과 반려(오케스트레이션): 루트 템플릿 경로(knowledge-base/, rag-agent-core/)는 런타임 개발 대상이 아닙니다. 감지된 변경={}",
                                                    forbidden_summary
                                                ),
                                            );
                                        }
                                    } else {
                                        let out_of_scope_paths = collect_out_of_scope_source_paths(
                                            &merged_source_paths,
                                            &task_snapshot.target_files,
                                        );
                                        if !out_of_scope_paths.is_empty() {
                                            let out_of_scope_summary =
                                                summarize_paths(&out_of_scope_paths, 8);
                                            let scope_summary =
                                                summarize_paths(&task_snapshot.target_files, 8);
                                            if is_work_scope_violation_guard_enabled() {
                                                failed_agent_id = selected_agents_snapshot
                                                    .first()
                                                    .map(|agent| agent.id.clone());
                                                failed_reason = Some(format!(
                                                    "failureKind=ScopeViolation targetFiles 범위를 벗어난 변경 감지. outOfScope={} allowedScope={}",
                                                    out_of_scope_summary, scope_summary
                                                ));
                                                for agent in &selected_agents_snapshot {
                                                    push_agent_stream_message(
                                                        &args.push_tx,
                                                        &workdir_string,
                                                        &agent.id,
                                                        "work-scope-verifier",
                                                        "stderr",
                                                        format!(
                                                            "WORK 결과 반려(오케스트레이션): failureKind=ScopeViolation outOfScope={} allowedScope={}",
                                                            out_of_scope_summary, scope_summary
                                                        ),
                                                    );
                                                }
                                            } else {
                                                for agent in &selected_agents_snapshot {
                                                    push_agent_stream_message(
                                                        &args.push_tx,
                                                        &workdir_string,
                                                        &agent.id,
                                                        "work-scope-verifier",
                                                        "system",
                                                        format!(
                                                            "경고(오케스트레이션): targetFiles 범위 밖 변경 감지(outOfScope={}, allowedScope={}) — scope guard 비활성으로 계속 진행",
                                                            out_of_scope_summary, scope_summary
                                                        ),
                                                    );
                                                }
                                            }
                                        } else {
                                            let target_file_hit_ratio = compute_target_file_hit_ratio(
                                                &task_snapshot.target_files,
                                                &merged_source_paths,
                                            );
                                            let metric_agent = selected_agents_snapshot
                                                .first()
                                                .cloned()
                                                .or_else(|| work_plan.lead.clone())
                                                .or_else(|| work_plan.workers.first().cloned());
                                            if let Some(metric_agent) = metric_agent {
                                                let _ = reporting::append_work_file_accuracy_metric(
                                                    &args.paths,
                                                    &workdir_string,
                                                    &task_snapshot.work_id,
                                                    &metric_agent.id,
                                                    &metric_agent.org_level,
                                                    target_file_hit_ratio,
                                                    task_snapshot.target_files.len(),
                                                    merged_source_paths.len(),
                                                    args.config.metrics_max_entries,
                                                )
                                                .await;
                                            }
                                            if args.config.work_target_file_hit_ratio_threshold > 0.0
                                                && target_file_hit_ratio + f64::EPSILON
                                                    < args.config.work_target_file_hit_ratio_threshold
                                            {
                                                if is_work_target_coverage_guard_enabled() {
                                                    failed_agent_id = selected_agents_snapshot
                                                        .first()
                                                        .map(|agent| agent.id.clone());
                                                    failed_reason = Some(format!(
                                                        "failureKind=TargetFileCoverageLow targetFiles 적중률 미달. ratio={:.2} threshold={:.2}",
                                                        target_file_hit_ratio,
                                                        args.config.work_target_file_hit_ratio_threshold
                                                    ));
                                                    for agent in &selected_agents_snapshot {
                                                        push_agent_stream_message(
                                                            &args.push_tx,
                                                            &workdir_string,
                                                            &agent.id,
                                                            "work-coverage-verifier",
                                                            "stderr",
                                                            format!(
                                                                "WORK 결과 반려(오케스트레이션): failureKind=TargetFileCoverageLow ratio={:.2} threshold={:.2}",
                                                                target_file_hit_ratio,
                                                                args.config.work_target_file_hit_ratio_threshold
                                                            ),
                                                        );
                                                    }
                                                } else {
                                                    for agent in &selected_agents_snapshot {
                                                        push_agent_stream_message(
                                                            &args.push_tx,
                                                            &workdir_string,
                                                            &agent.id,
                                                            "work-coverage-verifier",
                                                            "system",
                                                            format!(
                                                                "경고(오케스트레이션): targetFiles 적중률 미달(ratio={:.2}, threshold={:.2}) — coverage guard 비활성으로 계속 진행",
                                                                target_file_hit_ratio,
                                                                args.config.work_target_file_hit_ratio_threshold
                                                            ),
                                                        );
                                                    }
                                                }
                                            }
                                            if failed_reason.is_none() {
                                                let verifier_agent = selected_agents_snapshot
                                                    .first()
                                                    .cloned()
                                                    .or_else(|| {
                                                        work_plan
                                                            .lead
                                                            .clone()
                                                            .or_else(|| {
                                                                work_plan.workers.first().cloned()
                                                            })
                                                    });
                                                if let Some(verifier_agent) = verifier_agent {
                                                    let verification_timeout_ms =
                                                        resolve_cli_timeout_ms(&execution_settings);
                                                    if let Err(reason) =
                                                        run_work_verification_commands(
                                                            &args.push_tx,
                                                            &workdir_string,
                                                            &verifier_agent,
                                                            "work-verification-gate",
                                                            execution_git_root,
                                                            &task_snapshot,
                                                            verification_timeout_ms,
                                                        )
                                                        .await
                                                    {
                                                        failed_agent_id =
                                                            Some(verifier_agent.id.clone());
                                                        failed_reason = Some(reason.clone());
                                                        for agent in &selected_agents_snapshot {
                                                            push_agent_stream_message(
                                                                &args.push_tx,
                                                                &workdir_string,
                                                                &agent.id,
                                                                "work-verification-gate",
                                                                "stderr",
                                                                format!(
                                                                    "WORK 결과 반려(오케스트레이션): {}",
                                                                    reason
                                                                ),
                                                            );
                                                        }
                                                    } else {
                                                        let summary =
                                                            summarize_paths(&merged_source_paths, 8);
                                                        for agent in &selected_agents_snapshot {
                                                            push_agent_stream_message(
                                                                &args.push_tx,
                                                                &workdir_string,
                                                                &agent.id,
                                                                "work-change-verifier",
                                                                "system",
                                                                format!(
                                                                    "WORK 소스 변경 확인(오케스트레이션, commit fallback): {}",
                                                                    summary
                                                                ),
                                                            );
                                                        }
                                                    }
                                                } else {
                                                    let summary =
                                                        summarize_paths(&merged_source_paths, 8);
                                                    for agent in &selected_agents_snapshot {
                                                        push_agent_stream_message(
                                                            &args.push_tx,
                                                            &workdir_string,
                                                            &agent.id,
                                                            "work-change-verifier",
                                                            "system",
                                                            format!(
                                                                "WORK 소스 변경 확인(오케스트레이션, commit fallback): {}",
                                                                summary
                                                            ),
                                                        );
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    } else if failed_reason.is_none()
                        && let Some(selected_agent_snapshot) =
                            selected_agents_snapshot.first().cloned()
                    {
                        let auto_outcome = auto_stage_executor::execute_auto_stage_command(
                            &args.push_tx,
                            &args.execution_state,
                            &args.paths,
                            &args.workdir,
                            args.config.rag_engine_root.as_ref(),
                            execution_workdir_path,
                            &task_snapshot,
                            &stage_snapshot,
                            &selected_agent_snapshot,
                            &operating_mode_snapshot,
                            &policy_hash_snapshot,
                            &execution_settings,
                            args.config.metrics_max_entries,
                            args.config.work_target_file_hit_ratio_threshold,
                            true,
                            log_tail.clone(),
                        )
                        .await;
                        if !auto_outcome.is_success() {
                            failed_agent_id = Some(selected_agent_snapshot.id.clone());
                            failed_reason = Some(
                                auto_outcome
                                    .message()
                                    .unwrap_or("원인을 확인할 수 없습니다.")
                                    .to_string(),
                            );
                        }
                    }

                    if failed_reason.is_none() && stage_execution_key == "COMPOUND" {
                        if let Some(session) =
                            pending_worktree_sessions.remove(&task_snapshot.work_id)
                        {
                            match finalize_runtime_worktree_merge(
                                &args.workdir,
                                &session,
                                &task_snapshot.work_id,
                            )
                            .await
                            {
                                Ok(summary) => {
                                    let merged_line = format!(
                                        "[{}] [worktree] merged workId={} {}",
                                        Utc::now().to_rfc3339(),
                                        task_snapshot.work_id,
                                        summary
                                    );
                                    push_stdout(&args.logs, merged_line.clone()).await;
                                    push_log_message(
                                        &args.push_tx,
                                        &workdir_string,
                                        "stdout",
                                        &merged_line,
                                    );
                                }
                                Err(error) => {
                                    failed_agent_id = failed_agent_id.or_else(|| {
                                        selected_agents_snapshot
                                            .first()
                                            .map(|agent| agent.id.clone())
                                    });
                                    failed_reason =
                                        Some(format!("사이클 종료 병합 실패: {}", error));
                                }
                            }
                        }
                    }

                    // Phase 55: COMPOUND/SOLO_EXECUTE 성공 후 gh PR 자동 생성 (non-blocking spawn)
                    if failed_reason.is_none() && (stage_execution_key == "COMPOUND" || stage_execution_key == "SOLO_EXECUTE") {
                        let pr_workdir = args.workdir.clone();
                        let pr_work_id = task_snapshot.work_id.clone();
                        let pr_directive = task_snapshot.title.clone();
                        let pr_push_tx = args.push_tx.clone();
                        let pr_workdir_string = workdir_string.clone();
                        tokio::spawn(async move {
                            if let Some(pr_url) = auto_stage_executor::maybe_create_pr(
                                &pr_workdir,
                                &pr_work_id,
                                &pr_directive,
                            )
                            .await
                            {
                                tracing::info!(
                                    "Phase 55: Auto-created PR for work_id={}: {}",
                                    pr_work_id,
                                    pr_url
                                );
                                push_log_message(
                                    &pr_push_tx,
                                    &pr_workdir_string,
                                    "stdout",
                                    &format!(
                                        "[Phase55] COMPOUND 완료 후 PR 자동 생성: {}",
                                        pr_url
                                    ),
                                );
                            }
                        });
                    }

                    // Phase 28: REVIEW 성공 후 review-report.md에서 High 리스크 감지 → ADDITIONAL_WORK 자동 복귀
                    if failed_reason.is_none() && stage_execution_key == "REVIEW" {
                        let chief_agent_id = selected_agents_snapshot
                            .first()
                            .map(|a| a.id.clone())
                            .unwrap_or_default();
                        let review_output_dir = args
                            .workdir
                            .join(".agentCompany")
                            .join("work")
                            .join(&task_snapshot.work_id)
                            .join("review")
                            .join(&chief_agent_id);
                        if let Some(risk_summary) =
                            auto_stage_executor::parse_review_report_high_risks(&review_output_dir)
                                .await
                        {
                            let phase28_line = format!(
                                "[Phase28] REVIEW High 리스크 감지 → ADDITIONAL_WORK 복귀: {}",
                                risk_summary
                            );
                            push_stdout(&args.logs, phase28_line.clone()).await;
                            push_log_message(
                                &args.push_tx,
                                &workdir_string,
                                "stdout",
                                &phase28_line,
                            );
                            failed_agent_id = Some(chief_agent_id.clone());
                            failed_reason = Some(format!(
                                "failureKind=HighRiskReview {}", risk_summary
                            ));
                        }

                        // Phase 45: REVIEW 완료도 점수 파싱 → 로그 + 이벤트 발행
                        if failed_reason.is_none() {
                            if let Some((achieved, total)) =
                                auto_stage_executor::parse_review_completion_pct(&review_output_dir)
                                    .await
                            {
                                let pct = if total > 0 { achieved * 100 / total } else { 0 };
                                let phase45_line = format!(
                                    "[Phase45] REVIEW 달성도: {}/{} 항목 완료 ({}%%)",
                                    achieved, total, pct
                                );
                                push_stdout(&args.logs, phase45_line.clone()).await;
                                push_log_message(
                                    &args.push_tx,
                                    &workdir_string,
                                    "stdout",
                                    &phase45_line,
                                );
                                let _ = append_metrics_event(
                                    &args.paths,
                                    serde_json::json!({
                                        "eventType": "review.completion_score",
                                        "timestamp": chrono::Utc::now().to_rfc3339(),
                                        "workdir": workdir_string.as_str(),
                                        "workId": task_snapshot.work_id.as_str(),
                                        "achieved": achieved,
                                        "total": total,
                                        "pct": pct,
                                    }),
                                    args.config.metrics_max_entries,
                                )
                                .await;
                            }
                        }
                    }

                    if let Some(reason) = failed_reason.as_deref() {
                        let failed_agent = failed_agent_id
                            .clone()
                            .or_else(|| selected_agents_snapshot.first().map(|agent| agent.id.clone()))
                            .unwrap_or_else(|| "unknown-agent".to_string());

                        if is_task_pause_cancellation_reason(reason) {
                            if let Some(session) = active_worktree_session.clone() {
                                let checkpoint_message = format!(
                                    "work({}): pause checkpoint stage={}",
                                    task_snapshot.work_id, stage_execution_key
                                );
                                match checkpoint_runtime_worktree_commit(
                                    session.path.as_path(),
                                    &checkpoint_message,
                                )
                                .await
                                {
                                    Ok(Some(commit)) => {
                                        let checkpoint_line = format!(
                                            "[{}] [worktree] pause checkpoint committed workId={} stage={} commit={}",
                                            Utc::now().to_rfc3339(),
                                            task_snapshot.work_id,
                                            stage_execution_key,
                                            commit
                                        );
                                        push_stdout(&args.logs, checkpoint_line.clone()).await;
                                        push_log_message(
                                            &args.push_tx,
                                            &workdir_string,
                                            "stdout",
                                            &checkpoint_line,
                                        );
                                    }
                                    Ok(None) => {}
                                    Err(error) => {
                                        let checkpoint_line = format!(
                                            "pause checkpoint 커밋 실패(workId={}, stage={}): {}",
                                            task_snapshot.work_id, stage_execution_key, error
                                        );
                                        push_stderr(&args.logs, checkpoint_line.clone()).await;
                                        push_log_message(
                                            &args.push_tx,
                                            &workdir_string,
                                            "stderr",
                                            &checkpoint_line,
                                        );
                                    }
                                }
                                pending_worktree_sessions
                                    .insert(task_snapshot.work_id.clone(), session);
                            }

                            active_task.status = "paused".to_string();
                            let active_task_snapshot = active_task.clone();
                            let interrupted_event = RuntimeEvent {
                                timestamp: Utc::now().to_rfc3339(),
                                level: "info".to_string(),
                                stage: "PAUSED".to_string(),
                                agent: failed_agent.clone(),
                                workdir: workdir_string.clone(),
                                work_id: active_task_snapshot.work_id.clone(),
                                operating_mode: operating_mode_snapshot.clone(),
                                risk_level: normalize_task_risk(&active_task_snapshot),
                                policy_hash: policy_hash_snapshot.clone(),
                                title: Some(active_task_snapshot.title.clone()),
                                message: format!(
                                    "{} 자동 실행 중단(일시정지 요청): {}. task를 paused로 유지합니다.",
                                    stage_execution_key, reason
                                ),
                                source: Some("auto-cli".to_string()),
                            };

                            if let Some(processed) = runtime_state.processed_events.as_mut() {
                                *processed += 1;
                            }
                            runtime_state.updated_at = interrupted_event.timestamp.clone();

                            recent_events.insert(0, interrupted_event.clone());
                            recent_events.truncate(20);

                            let interrupted_live_state = LiveStateFile {
                                active_task: Some(active_task_snapshot.clone()),
                                last_event: Some(interrupted_event.clone()),
                                recent_events: recent_events.clone(),
                            };

                            let _ = args
                                .repository
                                .append_event(&args.paths, &interrupted_event)
                                .await;
                            let _ = args
                                .repository
                                .write_runtime_state(&args.paths, &runtime_state)
                                .await;
                            let _ = args
                                .repository
                                .write_live_state(&args.paths, &interrupted_live_state)
                                .await;
                            let _ = append_metrics_event(
                                &args.paths,
                                json!({
                                    "eventType": "stage.execution.interrupted",
                                    "timestamp": interrupted_event.timestamp,
                                    "workdir": interrupted_event.workdir,
                                    "workId": interrupted_event.work_id,
                                    "operatingMode": interrupted_event.operating_mode,
                                    "riskLevel": interrupted_event.risk_level,
                                    "policyHash": interrupted_event.policy_hash,
                                    "reason": interrupted_event.message,
                                    "interruptedType": "task-pause-signal",
                                    "stage": stage_execution_key.clone(),
                                    "agent": failed_agent,
                                }),
                                args.config.metrics_max_entries,
                            )
                            .await;

                            let interrupted_line = format!(
                                "[{}] [{}] {}",
                                interrupted_event.timestamp,
                                interrupted_event.agent,
                                interrupted_event.message
                            );
                            push_stdout(&args.logs, interrupted_line.clone()).await;
                            push_log_message(
                                &args.push_tx,
                                &workdir_string,
                                "stdout",
                                &interrupted_line,
                            );
                            push_snapshot(
                                &args.push_tx,
                                &workdir_string,
                                &args.repository,
                                &args.paths,
                                &args.logs,
                                true,
                            )
                            .await;

                            last_blocked_transition = None;
                            stage_index = 0;
                            task_index = find_next_runnable_task_index(&tasks, task_index)
                                .unwrap_or(tasks.len());
                            let _ =
                                write_tasks_with_merge(&args.repository, &args.paths, &tasks).await;
                            continue;
                        }

                        if is_runtime_stop_cancellation_reason(reason) {
                            if let Some(session) = active_worktree_session.clone() {
                                let checkpoint_message = format!(
                                    "work({}): runtime-stop checkpoint stage={}",
                                    task_snapshot.work_id, stage_execution_key
                                );
                                match checkpoint_runtime_worktree_commit(
                                    session.path.as_path(),
                                    &checkpoint_message,
                                )
                                .await
                                {
                                    Ok(Some(commit)) => {
                                        let checkpoint_line = format!(
                                            "[{}] [worktree] runtime-stop checkpoint committed workId={} stage={} commit={}",
                                            Utc::now().to_rfc3339(),
                                            task_snapshot.work_id,
                                            stage_execution_key,
                                            commit
                                        );
                                        push_stdout(&args.logs, checkpoint_line.clone()).await;
                                        push_log_message(
                                            &args.push_tx,
                                            &workdir_string,
                                            "stdout",
                                            &checkpoint_line,
                                        );
                                    }
                                    Ok(None) => {}
                                    Err(error) => {
                                        let checkpoint_line = format!(
                                            "runtime-stop checkpoint 커밋 실패(workId={}, stage={}): {}",
                                            task_snapshot.work_id, stage_execution_key, error
                                        );
                                        push_stderr(&args.logs, checkpoint_line.clone()).await;
                                        push_log_message(
                                            &args.push_tx,
                                            &workdir_string,
                                            "stderr",
                                            &checkpoint_line,
                                        );
                                    }
                                }
                                pending_worktree_sessions
                                    .insert(task_snapshot.work_id.clone(), session);
                            }

                            active_task.status = "pending".to_string();
                            let active_task_snapshot = active_task.clone();
                            let interrupted_event = RuntimeEvent {
                                timestamp: Utc::now().to_rfc3339(),
                                level: "info".to_string(),
                                stage: "PENDING".to_string(),
                                agent: failed_agent.clone(),
                                workdir: workdir_string.clone(),
                                work_id: active_task_snapshot.work_id.clone(),
                                operating_mode: operating_mode_snapshot.clone(),
                                risk_level: normalize_task_risk(&active_task_snapshot),
                                policy_hash: policy_hash_snapshot.clone(),
                                title: Some(active_task_snapshot.title.clone()),
                                message: format!(
                                    "{} 자동 실행 중단(런타임 정지 요청): {}. task를 pending으로 복구합니다.",
                                    stage_execution_key, reason
                                ),
                                source: Some("auto-cli".to_string()),
                            };

                            if let Some(processed) = runtime_state.processed_events.as_mut() {
                                *processed += 1;
                            }
                            runtime_state.updated_at = interrupted_event.timestamp.clone();

                            recent_events.insert(0, interrupted_event.clone());
                            recent_events.truncate(20);

                            let interrupted_live_state = LiveStateFile {
                                active_task: Some(active_task_snapshot.clone()),
                                last_event: Some(interrupted_event.clone()),
                                recent_events: recent_events.clone(),
                            };

                            let _ = args
                                .repository
                                .append_event(&args.paths, &interrupted_event)
                                .await;
                            let _ = args
                                .repository
                                .write_runtime_state(&args.paths, &runtime_state)
                                .await;
                            let _ = args
                                .repository
                                .write_live_state(&args.paths, &interrupted_live_state)
                                .await;
                            let _ = append_metrics_event(
                                &args.paths,
                                json!({
                                    "eventType": "stage.execution.interrupted",
                                    "timestamp": interrupted_event.timestamp,
                                    "workdir": interrupted_event.workdir,
                                    "workId": interrupted_event.work_id,
                                    "operatingMode": interrupted_event.operating_mode,
                                    "riskLevel": interrupted_event.risk_level,
                                    "policyHash": interrupted_event.policy_hash,
                                    "reason": interrupted_event.message,
                                    "interruptedType": "runtime-stop-signal",
                                    "stage": stage_execution_key.clone(),
                                    "agent": failed_agent,
                                }),
                                args.config.metrics_max_entries,
                            )
                            .await;

                            let interrupted_line = format!(
                                "[{}] [{}] {}",
                                interrupted_event.timestamp,
                                interrupted_event.agent,
                                interrupted_event.message
                            );
                            push_stdout(&args.logs, interrupted_line.clone()).await;
                            push_log_message(
                                &args.push_tx,
                                &workdir_string,
                                "stdout",
                                &interrupted_line,
                            );
                            push_snapshot(
                                &args.push_tx,
                                &workdir_string,
                                &args.repository,
                                &args.paths,
                                &args.logs,
                                true,
                            )
                            .await;

                            last_blocked_transition = None;
                            stage_index = 0;
                            task_index = find_next_runnable_task_index(&tasks, task_index)
                                .unwrap_or(tasks.len());
                            let _ =
                                write_tasks_with_merge(&args.repository, &args.paths, &tasks).await;
                            continue;
                        }

                        if let Some(session) = pending_worktree_sessions.remove(&task_snapshot.work_id)
                            && let Err(cleanup_error) =
                                cleanup_runtime_worktree(&args.workdir, &session).await
                        {
                            let cleanup_line = format!(
                                "worktree 정리 경고(workId={}): {}",
                                task_snapshot.work_id, cleanup_error
                            );
                            push_stderr(&args.logs, cleanup_line.clone()).await;
                            push_log_message(
                                &args.push_tx,
                                &workdir_string,
                                "stderr",
                                &cleanup_line,
                            );
                        }

                        active_task.status = "blocked".to_string();
                        let active_task_snapshot = active_task.clone();
                        let active_work_id = active_task_snapshot.work_id.clone();
                        let active_title = active_task_snapshot.title.clone();
                        let active_risk_level = normalize_task_risk(&active_task_snapshot);
                        let mut readjust_task: Option<WorkTask> = None;

                        if last_blocked_transition.as_deref() != Some(blocked_key.as_str()) {
                            let blocked_event = RuntimeEvent {
                                timestamp: Utc::now().to_rfc3339(),
                                level: "warning".to_string(),
                                stage: "BLOCKED".to_string(),
                                agent: failed_agent.clone(),
                                workdir: workdir_string.clone(),
                                work_id: active_work_id.clone(),
                                operating_mode: operating_mode_snapshot.clone(),
                                risk_level: active_risk_level.clone(),
                                policy_hash: policy_hash_snapshot.clone(),
                                title: Some(active_title.clone()),
                                message: format!("{} 자동 실행 실패: {}", stage_execution_key, reason),
                                source: Some("auto-cli".to_string()),
                            };

                            if let Some(processed) = runtime_state.processed_events.as_mut() {
                                *processed += 1;
                            }
                            runtime_state.updated_at = blocked_event.timestamp.clone();

                            recent_events.insert(0, blocked_event.clone());
                            recent_events.truncate(20);

                            let blocked_live_state = LiveStateFile {
                                active_task: Some(active_task_snapshot.clone()),
                                last_event: Some(blocked_event.clone()),
                                recent_events: recent_events.clone(),
                            };

                            let _ = args.repository.append_event(&args.paths, &blocked_event).await;
                            let _ = args
                                .repository
                                .write_runtime_state(&args.paths, &runtime_state)
                                .await;
                            let _ = args
                                .repository
                                .write_live_state(&args.paths, &blocked_live_state)
                                .await;
                            let failure_kind =
                                extract_failure_kind_from_reason(reason).unwrap_or_else(|| {
                                    "Unknown".to_string()
                                });
                            let reason_codes = extract_reason_codes_from_reason(reason);
                            let _ = append_metrics_event(
                                &args.paths,
                                json!({
                                    "eventType": "stage.execution.blocked",
                                    "timestamp": blocked_event.timestamp,
                                    "workdir": blocked_event.workdir,
                                    "workId": blocked_event.work_id,
                                    "operatingMode": blocked_event.operating_mode,
                                    "riskLevel": blocked_event.risk_level,
                                    "policyHash": blocked_event.policy_hash,
                                    "reason": blocked_event.message,
                                    "blockedType": "stage-cli-failure",
                                    "stage": stage_execution_key.clone(),
                                    "agent": blocked_event.agent,
                                    "failureKind": failure_kind,
                                    "reasonCodes": reason_codes,
                                }),
                                args.config.metrics_max_entries,
                            )
                            .await;

                            let blocked_line = format!(
                                "[{}] [{}] {}",
                                blocked_event.timestamp, blocked_event.agent, blocked_event.message
                            );
                            push_stdout(&args.logs, blocked_line.clone()).await;
                            push_log_message(&args.push_tx, &workdir_string, "stdout", &blocked_line);

                            // Phase 28: REVIEW/SOLO_EXECUTE High-Risk도 WORK 실패와 동일하게 ADDITIONAL_WORK readjustment 생성
                            if (stage_execution_key == "WORK" || stage_execution_key == "REVIEW" || stage_execution_key == "SOLO_EXECUTE")
                                && !has_open_readjustment_task(&tasks, &active_work_id)
                            {
                                let max_readjust_depth = resolve_max_readjust_depth();
                                if is_readjust_depth_within_limit(&active_work_id, max_readjust_depth) {
                                    let new_work_id =
                                        next_readjustment_work_id(&tasks, &active_work_id);
                                    let readjust = build_readjustment_task(
                                        &active_task_snapshot,
                                        new_work_id.clone(),
                                        reason,
                                    );
                                    tasks.push(readjust.clone());
                                    readjust_task = Some(readjust.clone());

                                    if execution_settings.directive_auto_approve {
                                        let readjust_directive_id = readjust
                                            .directive_id
                                            .as_deref()
                                            .unwrap_or("directive-unknown");
                                        let auto_approval_actor = read_directive_records_for_paths(&args.paths)
                                            .await
                                            .ok()
                                            .and_then(|directives| {
                                                directives
                                                    .iter()
                                                    .find(|item| item.directive_id == readjust_directive_id)
                                                    .map(|item| item.issued_by.clone())
                                            })
                                            .filter(|value| !value.trim().is_empty())
                                            .unwrap_or_else(|| "ceo-user".to_string());
                                        if let Err(err) = append_auto_approval_events(
                                            &args.paths,
                                            &workdir_string,
                                            readjust_directive_id,
                                            &readjust.work_id,
                                            &operating_mode_snapshot,
                                            &normalize_task_risk(&readjust),
                                            &policy_hash_snapshot,
                                            &readjust.assignee,
                                            &auto_approval_actor,
                                            args.config.metrics_max_entries,
                                        )
                                        .await
                                        {
                                            let error_line = format!(
                                                "readjust auto-approval append failed ({}): {}",
                                                readjust.work_id, err
                                            );
                                            push_stderr(&args.logs, error_line.clone()).await;
                                            push_log_message(
                                                &args.push_tx,
                                                &workdir_string,
                                                "stderr",
                                                &error_line,
                                            );
                                        }
                                    }

                                    let readjust_event = RuntimeEvent {
                                        timestamp: Utc::now().to_rfc3339(),
                                        level: "info".to_string(),
                                        stage: "PLAN".to_string(),
                                        agent: "chief-integration".to_string(),
                                        workdir: workdir_string.clone(),
                                        work_id: readjust.work_id.clone(),
                                        operating_mode: operating_mode_snapshot.clone(),
                                        risk_level: normalize_task_risk(&readjust),
                                        policy_hash: policy_hash_snapshot.clone(),
                                        title: Some(readjust.title.clone()),
                                        message: format!(
                                            "기존 work {} 직접 보정 금지. 재조정을 위한 새 task {} 생성",
                                            active_work_id, readjust.work_id
                                        ),
                                        source: Some("readjustment-task".to_string()),
                                    };

                                    if let Some(processed) = runtime_state.processed_events.as_mut() {
                                        *processed += 1;
                                    }
                                    runtime_state.updated_at = readjust_event.timestamp.clone();

                                    recent_events.insert(0, readjust_event.clone());
                                    recent_events.truncate(20);

                                    let readjust_live_state = LiveStateFile {
                                        active_task: Some(readjust.clone()),
                                        last_event: Some(readjust_event.clone()),
                                        recent_events: recent_events.clone(),
                                    };

                                    let _ = args.repository.append_event(&args.paths, &readjust_event).await;
                                    let _ = args
                                        .repository
                                        .write_runtime_state(&args.paths, &runtime_state)
                                        .await;
                                    let _ = args
                                        .repository
                                        .write_live_state(&args.paths, &readjust_live_state)
                                        .await;
                                    let _ = append_metrics_event(
                                        &args.paths,
                                        json!({
                                            "eventType": "task.readjustment.created",
                                            "timestamp": readjust_event.timestamp,
                                            "workdir": readjust_event.workdir,
                                            "fromWorkId": active_work_id,
                                            "workId": readjust_event.work_id,
                                            "directiveId": readjust.directive_id,
                                            "operatingMode": readjust_event.operating_mode,
                                            "riskLevel": readjust_event.risk_level,
                                            "policyHash": readjust_event.policy_hash,
                                            "reason": reason,
                                        }),
                                        args.config.metrics_max_entries,
                                    )
                                    .await;

                                    let readjust_line = format!(
                                        "[{}] [{}] {}",
                                        readjust_event.timestamp, readjust_event.agent, readjust_event.message
                                    );
                                    push_stdout(&args.logs, readjust_line.clone()).await;
                                    push_log_message(
                                        &args.push_tx,
                                        &workdir_string,
                                        "stdout",
                                        &readjust_line,
                                    );
                                } else {
                                    let skipped_line = format!(
                                        "readjust 생성 생략: maxDepth={} 도달 (workId={}, depth={})",
                                        max_readjust_depth,
                                        active_work_id,
                                        work_readjust_depth(&active_work_id)
                                    );
                                    push_stderr(&args.logs, skipped_line.clone()).await;
                                    push_log_message(
                                        &args.push_tx,
                                        &workdir_string,
                                        "stderr",
                                        &skipped_line,
                                    );
                                    // Phase 53: Maximum readjustment depth reached → emit escalation log event
                                    let escalation_message = format!(
                                        "[ESCALATION] work_id={} has reached maximum readjustment depth ({}). Chief manual intervention required.",
                                        active_work_id, max_readjust_depth
                                    );
                                    tracing::warn!("{}", escalation_message);
                                    push_log_message(
                                        &args.push_tx,
                                        &workdir_string,
                                        "warn",
                                        &escalation_message,
                                    );
                                }
                            }
                            push_snapshot(
                                &args.push_tx,
                                &workdir_string,
                                &args.repository,
                                &args.paths,
                                &args.logs,
                                true,
                            )
                            .await;
                        }

                        last_blocked_transition = Some(blocked_key);
                        if let Some(new_task) = readjust_task {
                            if let Some(index) = tasks
                                .iter()
                                .position(|task| task.work_id == new_task.work_id)
                            {
                                task_index = index;
                                stage_index = 0;
                            }
                        } else {
                            stage_index = 0;
                            task_index = find_next_runnable_task_index(&tasks, task_index + 1)
                                .unwrap_or(tasks.len());
                        }
                        let _ = write_tasks_with_merge(&args.repository, &args.paths, &tasks).await;
                        continue;
                    }

                    let blocked_suffix = format!("::{}_EXECUTION", stage_execution_key);
                    if last_blocked_transition
                        .as_deref()
                        .is_some_and(|value| value.ends_with(blocked_suffix.as_str()))
                    {
                        last_blocked_transition = None;
                    }
                }

                match archive_stage_record_to_history(
                    &args.workdir,
                    active_task,
                    stage,
                    &selected_agents,
                    &operating_mode,
                    &policy_hash,
                )
                .await
                {
                    Ok(Some(history_path)) => {
                        let relative_path = history_path
                            .strip_prefix(&args.workdir)
                            .unwrap_or(history_path.as_path())
                            .to_string_lossy()
                            .to_string();
                        let line = format!(
                            "[{}] [history-archive] {} {} -> {}",
                            Utc::now().to_rfc3339(),
                            active_task.work_id,
                            stage,
                            relative_path
                        );
                        push_stdout(&args.logs, line.clone()).await;
                        push_log_message(&args.push_tx, &workdir_string, "stdout", &line);

                        dispatch_history_reindex(HistoryReindexDispatchArgs {
                            rag_engine_root: args.config.rag_engine_root.clone(),
                            workdir: args.workdir.clone(),
                            company_dir: args.paths.company_dir.clone(),
                            workdir_string: workdir_string.clone(),
                            push_tx: args.push_tx.clone(),
                            logs: args.logs.clone(),
                            trigger: format!(
                                "history-archive:{}:{}",
                                active_task.work_id, stage
                            ),
                        })
                        .await;
                    }
                    Ok(None) => {}
                    Err(err) => {
                        let line = format!(
                            "history archive write failed (workId={}, stage={}): {}",
                            active_task.work_id, stage, err
                        );
                        push_stderr(&args.logs, line.clone()).await;
                        push_log_message(&args.push_tx, &workdir_string, "stderr", &line);
                    }
                }

                if stage == "COMPOUND" {
                    if let Some(session) = pending_worktree_sessions.remove(&active_task.work_id) {
                        match finalize_runtime_worktree_merge(
                            &args.workdir,
                            &session,
                            &active_task.work_id,
                        )
                        .await
                        {
                            Ok(summary) => {
                                let merged_line = format!(
                                    "[{}] [worktree] merged workId={} {}",
                                    Utc::now().to_rfc3339(),
                                    active_task.work_id,
                                    summary
                                );
                                push_stdout(&args.logs, merged_line.clone()).await;
                                push_log_message(
                                    &args.push_tx,
                                    &workdir_string,
                                    "stdout",
                                    &merged_line,
                                );
                            }
                            Err(error) => {
                                let merged_error_line = format!(
                                    "사이클 종료 병합 실패(workId={}): {}",
                                    active_task.work_id, error
                                );
                                push_stderr(&args.logs, merged_error_line.clone()).await;
                                push_log_message(
                                    &args.push_tx,
                                    &workdir_string,
                                    "stderr",
                                    &merged_error_line,
                                );
                            }
                        }
                    }
                    active_task.status = "done".to_string();
                }

                if stage_index < mode_stages.len() - 1 {
                    stage_index += 1;
                    // PLAN / WORK / REVIEW 완료 → 다음 스테이지를 즉시 처리하도록 루프를 깨운다.
                    args.loop_wakeup.notify_one();
                }
                let _ = write_tasks_with_merge(&args.repository, &args.paths, &tasks).await;
            }
        }
    }
}

async fn push_snapshot(
    push_tx: &broadcast::Sender<WsPushEvent>,
    workdir: &str,
    repository: &Arc<dyn RuntimeRepository>,
    paths: &RuntimePaths,
    logs: &Arc<RwLock<LogBuffers>>,
    is_running: bool,
) {
    let runtime_state = match repository.read_runtime_state_value(paths).await {
        Ok(value) => value,
        Err(err) => {
            error!("failed to read runtime state: {}", err);
            None
        }
    };
    let live_state = match repository.read_live_state_value(paths).await {
        Ok(value) => value,
        Err(err) => {
            error!("failed to read live state: {}", err);
            None
        }
    };
    let events = match repository.read_events_tail(paths, 30).await {
        Ok(value) => value,
        Err(err) => {
            error!("failed to read events: {}", err);
            vec![]
        }
    };

    let log_values = logs.read().await;
    let tasks = repository.read_tasks(paths).await.unwrap_or_default();

    let snapshot = RuntimeSnapshot {
        workdir: Some(workdir.to_string()),
        initialized: repository.workspace_exists(Path::new(workdir)).await,
        is_running,
        runtime_state,
        live_state,
        events,
        stdout: log_values.stdout_vec(),
        stderr: log_values.stderr_vec(),
        tasks,
    };

    let envelope = build_envelope("runtime:snapshot", snapshot);
    if let Ok(payload) = serde_json::to_value(envelope) {
        let _ = push_tx.send(WsPushEvent {
            workdir: Some(workdir.to_string()),
            payload,
        });
    }
}

fn push_log_message(
    push_tx: &broadcast::Sender<WsPushEvent>,
    workdir: &str,
    stream: &str,
    line: &str,
) {
    let payload = RuntimeLogPayload {
        workdir: workdir.to_string(),
        stream: stream.to_string(),
        line: line.to_string(),
        timestamp: Utc::now().to_rfc3339(),
    };

    let envelope = build_envelope("runtime:log", payload);
    if let Ok(value) = serde_json::to_value(envelope) {
        let _ = push_tx.send(WsPushEvent {
            workdir: Some(workdir.to_string()),
            payload: value,
        });
    }
}

fn push_agent_stream_message(
    push_tx: &broadcast::Sender<WsPushEvent>,
    workdir: &str,
    agent: &str,
    request_id: &str,
    stream: &str,
    content: impl Into<String>,
) {
    let content = content.into();
    let payload = RuntimeAgentStreamPayload {
        workdir: workdir.to_string(),
        agent: agent.to_string(),
        stream: stream.to_string(),
        content: truncate_stream_payload(&content),
        request_id: request_id.to_string(),
        timestamp: Utc::now().to_rfc3339(),
    };

    let envelope = build_envelope("runtime:agent_stream", payload);
    if let Ok(value) = serde_json::to_value(envelope) {
        let _ = push_tx.send(WsPushEvent {
            workdir: Some(workdir.to_string()),
            payload: value,
        });
    }
}

async fn push_stdout(logs: &Arc<RwLock<LogBuffers>>, line: String) {
    let mut write = logs.write().await;
    write.push_stdout(line);
}

async fn push_stderr(logs: &Arc<RwLock<LogBuffers>>, line: String) {
    let mut write = logs.write().await;
    write.push_stderr(line);
}

#[allow(dead_code)]
fn new_request_id() -> String {
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    format!("req-{}", millis)
}

#[cfg(test)]
mod tests {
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
            build_simple_mode_structured_fields(parsed, raw_instruction, "low", &[]);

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
        let (draft, _) = build_simple_mode_structured_fields(fields, "결제 장애 수정", "high", &[]);
        assert!(
            draft
                .non_goals
                .iter()
                .any(|item| item.contains("DB 스키마/운영 인프라"))
        );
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
