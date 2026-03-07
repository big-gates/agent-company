use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    application::ports::outbound::{RuntimeUserLayoutPoint, RuntimeUserLayoutSize},
    domain::runtime::entities::{RuntimeEvent, WorkTask},
};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeSnapshot {
    pub workdir: Option<String>,
    pub initialized: bool,
    pub is_running: bool,
    pub runtime_state: Option<Value>,
    pub live_state: Option<Value>,
    pub events: Vec<RuntimeEvent>,
    pub stdout: Vec<String>,
    pub stderr: Vec<String>,
    /// 현재 workdir의 전체 task 목록 (paused 포함)
    pub tasks: Vec<WorkTask>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkdirRequest {
    pub workdir: Option<String>,
    /// 하위 호환: reset=true 는 Hard 로 매핑된다
    pub reset: Option<bool>,
    /// "none" | "soft" | "hard" — reset 보다 우선한다
    pub reset_mode: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeTaskActionRequest {
    pub workdir: Option<String>,
    pub work_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeDirectiveRequest {
    pub workdir: Option<String>,
    pub instruction: Option<String>,
    pub priority: Option<String>,
    pub operating_mode: Option<String>,
    pub risk_level: Option<String>,
    #[serde(default)]
    pub target_chiefs: Vec<String>,
    pub due_by: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeDirectiveDraftRequest {
    pub workdir: Option<String>,
    pub instruction: Option<String>,
    pub operating_mode: Option<String>,
    pub risk_level: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeScalingPolicyRequest {
    pub workdir: Option<String>,
    pub min_members: Option<u32>,
    pub max_members: Option<u32>,
    pub target_throughput_per_member: Option<u32>,
    pub evaluation_interval_sec: Option<u64>,
    pub cooldown_sec: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeScalingReconcileRequest {
    pub workdir: Option<String>,
    pub chief_group_id: Option<String>,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeCommandRequest {
    pub workdir: Option<String>,
    pub agent: Option<String>,
    pub provider: Option<String>,
    pub language: Option<String>,
    pub command: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeCommandCancelRequest {
    pub workdir: Option<String>,
    pub agent: Option<String>,
    pub request_id: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeAgentMessageRequest {
    pub workdir: Option<String>,
    pub work_id: Option<String>,
    pub from_agent: Option<String>,
    pub to_agent: Option<String>,
    pub channel: Option<String>,
    pub operating_mode: Option<String>,
    pub risk_level: Option<String>,
    pub summary: Option<String>,
    pub required_action: Option<String>,
    pub required_approver: Option<String>,
    pub due_by: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeApprovalValidateRequest {
    pub workdir: Option<String>,
    pub work_id: Option<String>,
    pub from_stage: Option<String>,
    pub to_stage: Option<String>,
    pub approver_agent_id: Option<String>,
    pub risk_level: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeUserApprovalRequest {
    pub workdir: Option<String>,
    pub work_id: Option<String>,
    pub transition_key: Option<String>,
    pub approved: Option<bool>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeOperatingModeRequest {
    pub workdir: Option<String>,
    pub operating_mode: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeCreateAgentRequest {
    pub workdir: Option<String>,
    #[serde(rename = "type")]
    pub agent_type: Option<String>,
    pub display_name: Option<String>,
    pub persona_summary: Option<String>,
    pub org_level: Option<String>,
    pub role_name: Option<String>,
    pub primary_goal: Option<String>,
    pub reports_to: Option<String>,
    // AGENTS.md Section 4 — persona minimum fields
    pub tone: Option<String>,
    #[serde(default)]
    pub strengths: Vec<String>,
    #[serde(default)]
    pub limitations: Vec<String>,
    #[serde(default)]
    pub primary_kpis: Vec<String>,
    /// Phase 59: per-agent model override
    pub model_override: Option<String>,
    /// P4: domain specialization
    pub domain: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeUpdateAgentRequest {
    pub workdir: Option<String>,
    #[serde(rename = "type")]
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

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeSaveAgentLayoutRequest {
    pub workdir: Option<String>,
    #[serde(default)]
    pub positions: BTreeMap<String, RuntimeUserLayoutPoint>,
    #[serde(default)]
    pub sizes: BTreeMap<String, RuntimeUserLayoutSize>,
    pub zoom: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeSettingsRequest {
    pub workdir: Option<String>,
    #[serde(default)]
    pub workdirs: Vec<String>,
    #[serde(default)]
    pub execution: Option<RuntimeExecutionSettingsRequest>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeExecutionSettingsRequest {
    pub cli_timeout_ms: Option<u64>,
    pub base_branch: Option<String>,
    pub directive_auto_approve: Option<bool>,
    pub codex_extra_args: Option<String>,
    pub claude_extra_args: Option<String>,
    pub gemini_extra_args: Option<String>,
    pub reasoning_provider: Option<String>,
    pub reasoning_model: Option<String>,
    pub reasoning_thinking_budget: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeExecutionSettingsResponse {
    pub cli_timeout_ms: u64,
    pub base_branch: String,
    pub directive_auto_approve: bool,
    pub codex_extra_args: String,
    pub claude_extra_args: String,
    pub gemini_extra_args: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reasoning_provider: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reasoning_model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reasoning_thinking_budget: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeSettingsResponse {
    pub workdir: Option<String>,
    pub workdirs: Vec<String>,
    pub settings_path: String,
    pub execution: RuntimeExecutionSettingsResponse,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeWorktreeDeleteRequest {
    pub workdir: Option<String>,
    pub key: Option<String>,
    pub all: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeWorktreeItemResponse {
    pub key: String,
    pub path: String,
    pub branch: Option<String>,
    pub head: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeWorktreesResponse {
    pub workdir: String,
    pub root: String,
    pub items: Vec<RuntimeWorktreeItemResponse>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeWorktreeDeleteResponse {
    pub ok: bool,
    pub message: String,
    pub removed: Vec<String>,
    pub failed: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeCommandResponse {
    pub ok: bool,
    pub request_id: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeAgentMessageResponse {
    pub ok: bool,
    pub request_id: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeDirectiveResponse {
    pub ok: bool,
    pub directive_id: String,
    pub status: String,
    pub request_id: String,
    pub message: String,
    /// Phase 54: Pre-directive complexity gate warning (present if instruction is complex)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub complexity_warning: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeDirectiveStatusResponse {
    pub ok: bool,
    pub request_id: String,
    pub workdir: String,
    pub directive_id: String,
    pub status: String,
    pub terminal: bool,
    pub task_count: usize,
    pub completed_tasks: usize,
    pub blocked_tasks: usize,
    pub active_tasks: usize,
    #[serde(default)]
    pub work_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_stage: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocked_reason: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeDirectiveDraftResponse {
    pub ok: bool,
    pub source_instruction: String,
    pub draft_instruction: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub goal: Option<String>,
    #[serde(default)]
    pub target_files: Vec<String>,
    #[serde(default)]
    pub verification_commands: Vec<String>,
    #[serde(default)]
    pub non_goals: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_summary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estimated_minutes: Option<u32>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub checklist_items: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notices: Vec<String>,
    /// Phase 18: 유사 에피소드 기반 예상 사이클 수
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub estimated_cycles: Option<u32>,
    /// Phase 18: 유사 에피소드 수
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub similar_episodes_count: Option<usize>,
    /// Phase 18: 유사 에피소드 실패율
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub similar_failure_rate: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeScalingPolicyItem {
    pub min_members: u32,
    pub max_members: u32,
    pub target_throughput_per_member: u32,
    pub evaluation_interval_sec: u64,
    pub cooldown_sec: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeScalingPolicyResponse {
    pub workdir: String,
    pub policy: RuntimeScalingPolicyItem,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeScalingPolicySaveResponse {
    pub ok: bool,
    pub request_id: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeScalingLeadStatus {
    pub required: bool,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeScalingMembersStatus {
    pub desired: usize,
    pub active: usize,
    pub draining: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeScalingStatusResponse {
    pub workdir: String,
    pub chief_group_id: String,
    pub queue_depth: usize,
    pub in_progress_work_orders: usize,
    pub risk_high_count: usize,
    pub lead: RuntimeScalingLeadStatus,
    pub members: RuntimeScalingMembersStatus,
    pub controller_state: String,
    pub last_evaluated_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeScalingDecisionItem {
    pub role_type: String,
    pub action: String,
    pub delta: i32,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeScalingReconcileResponse {
    pub ok: bool,
    pub request_id: String,
    pub state: String,
    pub applied_decisions: Vec<RuntimeScalingDecisionItem>,
    pub status: RuntimeScalingStatusResponse,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeScalingSocketPayload {
    pub workdir: String,
    pub chief_group_id: String,
    pub state: String,
    pub event_type: String,
    pub reason: String,
    pub timestamp: String,
    pub decisions: Vec<RuntimeScalingDecisionItem>,
    pub status: RuntimeScalingStatusResponse,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderStatusItem {
    pub provider: String,
    pub binary: String,
    pub installed: bool,
    pub creatable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeProvidersResponse {
    pub providers: Vec<ProviderStatusItem>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeAgentGuidelineRoleItem {
    pub role_name: String,
    pub org_level: String,
    pub source_path: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeAgentGuidelinesResponse {
    pub workdir: String,
    pub docs_root: String,
    pub org_levels: Vec<String>,
    pub roles: Vec<RuntimeAgentGuidelineRoleItem>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeApprovalRuleItem {
    pub from_stage: String,
    pub to_stage: String,
    pub transition_key: String,
    pub required_org_levels: Vec<String>,
    pub requires_user_approval: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeOrgChartNodeItem {
    pub agent_id: String,
    pub display_name: String,
    pub agent_type: String,
    pub org_level: String,
    pub role_name: String,
    pub primary_goal: String,
    pub group_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub team_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reports_to: Option<String>,
    pub approvable_transitions: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeOrgChartGroupItem {
    pub group_id: String,
    pub group_name: String,
    pub root_agent_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chief_agent_id: Option<String>,
    pub lead_agent_ids: Vec<String>,
    pub member_agent_ids: Vec<String>,
    pub agent_ids: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeOrgChartResponse {
    pub workdir: String,
    pub generated_at: String,
    pub operating_mode: String,
    pub org_levels: Vec<String>,
    pub nodes: Vec<RuntimeOrgChartNodeItem>,
    pub groups: Vec<RuntimeOrgChartGroupItem>,
    pub approval_rules: Vec<RuntimeApprovalRuleItem>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeApprovalValidateApprover {
    pub agent_id: String,
    pub display_name: String,
    pub org_level: String,
    pub role_name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeApprovalValidateResponse {
    pub ok: bool,
    pub allowed: bool,
    pub transition_key: String,
    pub operating_mode: String,
    pub required_org_levels: Vec<String>,
    pub requires_user_approval: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approver: Option<RuntimeApprovalValidateApprover>,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeUserApprovalResponse {
    pub ok: bool,
    pub request_id: String,
    pub transition_key: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeStageInputTokenSummaryItem {
    pub stage: String,
    pub samples: usize,
    pub p50_input_tokens: usize,
    pub p95_input_tokens: usize,
    pub latest_input_tokens: usize,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeStageInputTokenCalibrationSummaryItem {
    pub stage: String,
    pub samples: usize,
    pub p50_scale: f64,
    pub p95_scale: f64,
    pub latest_scale: f64,
    pub avg_abs_error_tokens: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeContextWarningItem {
    pub timestamp: String,
    pub stage: String,
    pub agent: String,
    #[serde(default)]
    pub reason_codes: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primary_reason_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_kind: Option<String>,
    #[serde(default)]
    pub reasons: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeReasonCodeSummaryItem {
    pub reason_code: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reason_codes: Vec<String>,
    pub count: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_stage: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_timestamp: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recovery_attempts: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recovery_successes: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_recovered_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeMemberScorePolicyItem {
    pub base_implementation_profile_bonus: i32,
    pub backend_match_bonus: i32,
    pub backend_fallback_bonus: i32,
    pub rag_match_bonus: i32,
    pub rag_fallback_bonus: i32,
    pub frontend_match_bonus: i32,
    pub frontend_fallback_bonus: i32,
    pub quality_match_bonus: i32,
    pub quality_fallback_bonus: i32,
    pub high_risk_bonus: i32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeMemberScorePolicyApplyRequest {
    pub workdir: Option<String>,
    #[serde(default)]
    pub policy: Option<RuntimeMemberScorePolicyItem>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval_id: Option<String>,
    #[serde(default)]
    pub force: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeMemberScorePolicyPreviewRequest {
    pub workdir: Option<String>,
    #[serde(default)]
    pub policy: Option<RuntimeMemberScorePolicyItem>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeMemberScorePolicyPreviewResponse {
    pub ok: bool,
    pub request_id: String,
    pub message: String,
    pub workdir: String,
    pub current: RuntimeMemberScorePolicyItem,
    pub proposed: RuntimeMemberScorePolicyItem,
    pub before: RuntimeMemberScoreTuningSummary,
    pub projected_after: RuntimeMemberScoreTuningSummary,
    pub recommendation_distance_before: i32,
    pub recommendation_distance_after: i32,
    pub requires_approval: bool,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeMemberScorePolicyApproveRequest {
    pub workdir: Option<String>,
    #[serde(default)]
    pub policy: Option<RuntimeMemberScorePolicyItem>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeMemberScorePolicyApproveResponse {
    pub ok: bool,
    pub request_id: String,
    pub message: String,
    pub workdir: String,
    pub approval_id: String,
    pub approval_expires_at: String,
    pub proposed: RuntimeMemberScorePolicyItem,
    pub before: RuntimeMemberScoreTuningSummary,
    pub projected_after: RuntimeMemberScoreTuningSummary,
    pub recommendation_distance_before: i32,
    pub recommendation_distance_after: i32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeMemberScorePolicyRollbackRequest {
    pub workdir: Option<String>,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeMemberScorePolicyApplyResponse {
    pub ok: bool,
    pub request_id: String,
    pub message: String,
    pub workdir: String,
    pub policy_path: String,
    pub applied: RuntimeMemberScorePolicyItem,
    pub before: RuntimeMemberScoreTuningSummary,
    pub after: RuntimeMemberScoreTuningSummary,
    pub recommendation_distance_before: i32,
    pub recommendation_distance_after: i32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeMemberScorePolicyRollbackResponse {
    pub ok: bool,
    pub request_id: String,
    pub message: String,
    pub workdir: String,
    pub policy_path: String,
    pub rolled_back_to: RuntimeMemberScorePolicyItem,
    pub before: RuntimeMemberScoreTuningSummary,
    pub after: RuntimeMemberScoreTuningSummary,
    pub recommendation_distance_before: i32,
    pub recommendation_distance_after: i32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeMemberScoreTuningSummary {
    pub sample_count: usize,
    pub blocked_rate: f64,
    pub avg_file_accuracy: f64,
    pub rework_rate: f64,
    pub confidence: String,
    pub recommendation_reason: String,
    pub current: RuntimeMemberScorePolicyItem,
    pub recommended: RuntimeMemberScorePolicyItem,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeMetricsResponse {
    pub workdir: String,
    pub count: usize,
    pub source_path: String,
    #[serde(default)]
    pub stage_input_tokens: Vec<RuntimeStageInputTokenSummaryItem>,
    #[serde(default)]
    pub stage_token_calibration: Vec<RuntimeStageInputTokenCalibrationSummaryItem>,
    #[serde(default)]
    pub context_warnings: Vec<RuntimeContextWarningItem>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocked_reason_codes: Vec<RuntimeReasonCodeSummaryItem>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub degraded_reason_codes: Vec<RuntimeReasonCodeSummaryItem>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub member_score_tuning: Option<RuntimeMemberScoreTuningSummary>,
    pub events: Vec<Value>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeOperatingModeResponse {
    pub workdir: String,
    pub operating_mode: String,
    pub available_modes: Vec<String>,
    pub initialized: bool,
    pub config_path: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeMigrateAgentsResponse {
    pub ok: bool,
    pub migrated_count: usize,
    pub total_agents: usize,
    pub details: Vec<RuntimeMigrateDetail>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeMigrateDetail {
    pub agent_id: String,
    pub display_name: String,
    pub old_org_level: String,
    pub new_org_level: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeCycleReportResponse {
    pub work_id: String,
    pub title: String,
    pub content: String,
    pub saved_at: String,
    pub has_report: bool,
    pub file_name: String,
    pub follow_up_suggested: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub follow_up_summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub follow_up_directive_draft: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report_phase: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report_phase_message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub report_phase_updated_at: Option<String>,
    /// Phase 50: REVIEW 달성도 (0-100%). REVIEW 단계 review-report.md에서 파싱된 완료율.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub completion_pct: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeLogPayload {
    pub workdir: String,
    pub stream: String,
    pub line: String,
    pub timestamp: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeAgentStreamPayload {
    pub workdir: String,
    pub agent: String,
    pub stream: String,
    pub content: String,
    pub request_id: String,
    pub timestamp: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeSubscribePayload {
    pub workdir: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeSubscribeMessage {
    #[serde(rename = "type")]
    pub message_type: String,
    pub payload: Option<RuntimeSubscribePayload>,
    pub workdir: Option<String>,
    pub request_id: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeErrorPayload {
    pub error_code: String,
    pub message: String,
    pub request_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeEpisodeSummary {
    pub work_id: String,
    pub task_title: String,
    pub outcome: String,
    pub file_accuracy: Option<f64>,
    pub insights_count: usize,
    pub created_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub execution_mode: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeAgentExperienceSummary {
    pub agent_id: String,
    pub episode_count: usize,
    pub avg_file_accuracy: f64,
    pub success_rate: f64,
    pub experience_score: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeExperienceStatsResponse {
    pub total_episodes: usize,
    pub avg_file_accuracy: Option<f64>,
    pub recent_accuracy_trend: Vec<f64>,
    pub top_insights: Vec<String>,
    pub recent_episodes: Vec<RuntimeEpisodeSummary>,
    pub top_agents: Vec<RuntimeAgentExperienceSummary>,
    /// 가장 최근부터 연속으로 실패한 횟수 (Phase 10)
    pub consecutive_failures: usize,
    /// 전체 에피소드에서 가장 자주 등장하는 failure_kind (Phase 10)
    pub most_frequent_failure_kind: Option<String>,
    /// 전체 기간 성공률 0.0~1.0 (Phase 13)
    pub success_rate_all: f64,
    /// 최근 7일 성공률 0.0~1.0 — 에피소드 없으면 None (Phase 13)
    pub success_rate_7d: Option<f64>,
    /// 전체 실패 에피소드 수 (Phase 13)
    pub total_failures: usize,
    /// 경험 건강 점수 0-100 (Phase 16)
    pub health_score: u32,
    /// Phase 54: 최근 에피소드의 REVIEW 달성률 평균 0-100 (None = 데이터 없음)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avg_review_completion_pct: Option<f64>,
    /// Phase R5: 평균 보정 계수 (1.0=정확, <1.0=과신, >1.0=과소평가, None=데이터 부족)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avg_calibration_factor: Option<f64>,
}

// ── Phase 24: Episode Timeline ────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeExperienceTimelineResponse {
    pub workdir: String,
    pub days: usize,
    pub items: Vec<RuntimeEpisodeDayItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeEpisodeDayItem {
    pub date: String,
    pub success_count: usize,
    pub failure_count: usize,
    pub total_count: usize,
}

// ── Learning Engine ──────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeLearningExtractResponse {
    pub success: bool,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeLearningStatsResponse {
    pub has_learning_engine: bool,
    pub has_data: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub summary: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub features_size_bytes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rewards_size_bytes: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeQualityPredictRequest {
    pub workdir: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeQualityPredictResponse {
    pub prediction: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeLearningTrainRequest {
    pub workdir: Option<String>,
    pub timesteps: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeLearningTrainResponse {
    pub success: bool,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeLearningPredictRequest {
    pub workdir: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeLearningPredictResponse {
    pub recommendation: serde_json::Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

// ── Layer 4: Prompt Evolution ─────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeEvoInitRequest {
    pub workdir: Option<String>,
    pub pop_size: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeEvoInitResponse {
    pub status: String,
    pub generation: u32,
    pub population_size: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeEvoSelectRequest {
    pub workdir: Option<String>,
    pub work_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub epsilon: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeEvoSelectResponse {
    pub genome_id: String,
    pub generation: u32,
    pub genes: serde_json::Value,
    pub modifiers: serde_json::Value,
    pub fitness: f64,
    pub episode_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeEvoEvolveResponse {
    pub status: String,
    pub generation: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prev_best_fitness: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prev_best_genome_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_best_genome_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub elite_preserved: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub population_size: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeEvoStatusResponse {
    pub initialized: bool,
    pub generation: u32,
    pub population_size: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total_assignments: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub best_genome_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub best_fitness: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub avg_fitness: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub best_genes: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub genomes: Option<serde_json::Value>,
}

// ── Layer 5: Meta-Learning (Self-Improvement Loop) ───────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeMetaAnalyzeResponse {
    pub bottleneck_count: u32,
    pub bottlenecks: serde_json::Value,
    pub directive_count: u32,
    pub directives: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeMetaStatusResponse {
    pub total_directives: u32,
    pub pending: u32,
    pub approved: u32,
    pub executed: u32,
    pub rejected: u32,
    pub directives: serde_json::Value,
    pub ab_tests: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeMetaApproveRequest {
    pub workdir: Option<String>,
    pub directive_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeMetaApproveResponse {
    pub status: String,
    pub directive_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub directive_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_files: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dod: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verification_commands: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeMetaABCreateRequest {
    pub workdir: Option<String>,
    pub directive_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeMetaABEvalRequest {
    pub workdir: Option<String>,
    pub test_id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeMetaABResponse {
    pub result: serde_json::Value,
}

// ── Phase 25: Next Directive Suggestion ──────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeNextDirectiveSuggestionResponse {
    pub workdir: String,
    pub has_suggestion: bool,
    pub suggested_next_directive: Option<String>,
    pub reason: Option<String>,
    pub based_on_work_id: Option<String>,
    pub generated_at: Option<String>,
}

// ── Phase 33: Agent Heatmap ───────────────────────────────────────────────────

/// 에이전트 × 단계별 성공/실패 집계 행
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeAgentHeatmapRow {
    pub agent_id: String,
    /// 단계별 성공률: key = "PLAN"|"WORK"|"REVIEW"|"COMPOUND", value = 0.0~1.0 (None = 데이터 없음)
    pub stage_success_rates: std::collections::HashMap<String, f64>,
    /// 단계별 총 실행 횟수
    pub stage_total_counts: std::collections::HashMap<String, usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeAgentHeatmapResponse {
    pub workdir: String,
    pub rows: Vec<RuntimeAgentHeatmapRow>,
    pub stages: Vec<String>,
}

// ── Phase 42: 사이클 완료율 ──────────────────────────────────────────────────

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeCycleCompletionResponse {
    pub workdir: String,
    pub total_cycles: usize,
    pub success_count: usize,
    pub failure_count: usize,
    pub success_rate: f64,
    pub recent_trend: Vec<CycleCompletionDayItem>,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CycleCompletionDayItem {
    pub date: String,
    pub success: usize,
    pub failure: usize,
}

// Phase 49: CEO 지시 이력 API
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeDirectiveHistoryItem {
    pub directive_id: String,
    pub instruction_preview: String,
    pub created_at: String,
    pub episode_count: u32,
    pub success_count: u32,
    pub failure_count: u32,
    pub last_outcome: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeDirectiveHistoryResponse {
    pub workdir: String,
    pub items: Vec<RuntimeDirectiveHistoryItem>,
    pub total: usize,
}
