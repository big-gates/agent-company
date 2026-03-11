pub mod v1;

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, patch, post},
};
use chrono::Utc;
use serde::Deserialize;
use serde_json::json;

use crate::{
    application::{
        dto::runtime::{
            RuntimeAgentGuidelinesResponse, RuntimeAgentMessageRequest,
            RuntimeAgentMessageResponse, RuntimeApprovalValidateRequest,
            RuntimeApprovalValidateResponse, RuntimeCommandCancelRequest, RuntimeCommandRequest,
            RuntimeCommandResponse, RuntimeCreateAgentRequest, RuntimeCycleReportResponse,
            RuntimeDirectiveDraftRequest, RuntimeDirectiveDraftResponse, RuntimeDirectiveRequest,
            RuntimeDirectiveResponse, RuntimeDirectiveStatusResponse, RuntimeEvoEvolveResponse,
            RuntimeEvoInitRequest, RuntimeEvoInitResponse, RuntimeEvoSelectRequest,
            RuntimeEvoSelectResponse, RuntimeEvoStatusResponse, RuntimeExperienceStatsResponse,
            RuntimeExperienceTimelineResponse, RuntimeLearningExtractResponse,
            RuntimeLearningPredictRequest, RuntimeLearningPredictResponse,
            RuntimeLearningStatsResponse, RuntimeLearningTrainRequest,
            RuntimeLearningTrainResponse, RuntimeMemberScorePolicyApplyRequest,
            RuntimeMemberScorePolicyApplyResponse, RuntimeMemberScorePolicyApproveRequest,
            RuntimeMemberScorePolicyApproveResponse, RuntimeMemberScorePolicyPreviewRequest,
            RuntimeMemberScorePolicyPreviewResponse, RuntimeMemberScorePolicyRollbackRequest,
            RuntimeMemberScorePolicyRollbackResponse, RuntimeMetaABCreateRequest,
            RuntimeMetaABEvalRequest, RuntimeMetaABResponse, RuntimeMetaAnalyzeResponse,
            RuntimeMetaApproveRequest, RuntimeMetaApproveResponse, RuntimeMetaStatusResponse,
            RuntimeMetricsResponse, RuntimeMigrateAgentsResponse,
            RuntimeNextDirectiveSuggestionResponse, RuntimeOperatingModeRequest,
            RuntimeOperatingModeResponse, RuntimeOrgChartResponse, RuntimeProvidersResponse,
            RuntimeQualityPredictRequest, RuntimeQualityPredictResponse,
            RuntimeSaveAgentLayoutRequest, RuntimeScalingPolicyRequest,
            RuntimeScalingPolicyResponse, RuntimeScalingPolicySaveResponse,
            RuntimeScalingReconcileRequest, RuntimeScalingReconcileResponse,
            RuntimeScalingStatusResponse, RuntimeSettingsRequest, RuntimeSettingsResponse,
            RuntimeSnapshot, RuntimeTaskActionRequest, RuntimeUpdateAgentRequest,
            RuntimeUserApprovalRequest, RuntimeUserApprovalResponse, RuntimeWorktreeDeleteRequest,
            RuntimeWorktreeDeleteResponse, RuntimeWorktreesResponse, WorkdirRequest,
        },
        errors::{ApplicationError, ApplicationErrorKind},
        ports::outbound::{ResetMode, RuntimeUserAgent, RuntimeUserLayout},
        usecases::runtime_control::{CreateAgentInput, UpdateAgentInput},
    },
    infrastructure::bootstrap::AppState,
};

const USER_APPROVAL_ACTOR_HEADER: &str = "x-agent-company-user-id";
const USER_ROLE_HEADER: &str = "x-agent-company-user-role";
const USER_APPROVAL_TOKEN_HEADER: &str = "x-agent-company-user-token";
const USER_APPROVAL_TOKEN_ENV: &str = "AGENT_COMPANY_USER_APPROVAL_TOKEN";

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/runtime/health", get(health))
        .route("/api/runtime/status", get(status))
        .route("/api/runtime/init", post(init))
        .route("/api/runtime/start", post(start))
        .route("/api/runtime/stop", post(stop))
        .route("/api/runtime/providers", get(providers))
        .route(
            "/api/runtime/mode",
            get(operating_mode).post(save_operating_mode),
        )
        .route("/api/runtime/metrics", get(runtime_metrics))
        .route(
            "/api/runtime/member-score-policy/preview",
            post(preview_member_score_policy),
        )
        .route(
            "/api/runtime/member-score-policy/approve",
            post(approve_member_score_policy),
        )
        .route(
            "/api/runtime/member-score-policy/apply",
            post(apply_member_score_policy),
        )
        .route(
            "/api/runtime/member-score-policy/rollback",
            post(rollback_member_score_policy),
        )
        .route("/api/runtime/agent-guidelines", get(agent_guidelines))
        .route("/api/runtime/org-chart", get(org_chart))
        .route(
            "/api/runtime/directives/draft",
            post(create_directive_draft),
        )
        .route("/api/runtime/directives", post(create_directive))
        .route(
            "/api/runtime/directives/{directive_id}/status",
            get(directive_status),
        )
        .route(
            "/api/runtime/scaling/policy",
            get(scaling_policy).post(save_scaling_policy),
        )
        .route("/api/runtime/scaling/status", get(scaling_status))
        .route("/api/runtime/scaling/reconcile", post(reconcile_scaling))
        .route("/api/runtime/approval/validate", post(validate_approval))
        .route("/api/runtime/approval/user", post(record_user_approval))
        .route("/api/runtime/messages", post(receive_agent_message))
        .route("/api/runtime/settings", get(settings).post(save_settings))
        .route(
            "/api/runtime/worktrees",
            get(worktrees).post(delete_worktrees),
        )
        .route("/api/runtime/agents", get(list_agents).post(create_agent))
        .route(
            "/api/runtime/agents/layout",
            get(agent_layout).post(save_agent_layout),
        )
        .route(
            "/api/runtime/agents/{agent_id}",
            patch(update_agent).delete(delete_agent),
        )
        .route("/api/runtime/command/cancel", post(cancel_command))
        .route("/api/runtime/command", post(command))
        .route("/api/runtime/tasks/pause", post(pause_task))
        .route("/api/runtime/tasks/resume", post(resume_task))
        .route("/api/runtime/tasks/retry", post(retry_task))
        .route("/api/runtime/tasks/delete", post(delete_task))
        .route("/api/runtime/logs", get(latest_logs))
        .route("/api/runtime/cycle-report", get(cycle_report))
        .route("/api/runtime/cycle-report/export", get(cycle_report_export))
        .route("/api/runtime/experience-stats", get(experience_stats))
        .route("/api/runtime/experience-timeline", get(experience_timeline))
        .route(
            "/api/runtime/next-directive-suggestion",
            get(next_directive_suggestion),
        )
        .route("/api/runtime/agent-heatmap", get(agent_heatmap))
        .route("/api/runtime/cycle-completion", get(cycle_completion))
        .route("/api/runtime/directives/history", get(directive_history))
        .route("/api/runtime/migrate-agents", post(migrate_agents))
        // Team templates
        .route("/api/runtime/team-templates", get(list_team_templates))
        .route(
            "/api/runtime/team-templates/deploy",
            post(deploy_team_template),
        )
        .route(
            "/api/runtime/team-templates/recommend",
            get(recommend_team_templates),
        )
        .route("/api/runtime/team-templates/generate", post(generate_team))
        .route(
            "/api/runtime/team-templates/auto-compose",
            post(auto_compose_team),
        )
        // Team export/import
        .route("/api/runtime/agents/export", get(export_agents))
        .route("/api/runtime/agents/import", post(import_agents))
        // Phase 57: runtime loop pause/resume
        .route("/api/runtime/pause", post(pause_runtime))
        .route("/api/runtime/resume", post(resume_runtime))
        // Learning Engine
        .route("/api/runtime/learning/extract", post(learning_extract))
        .route("/api/runtime/learning/stats", get(learning_stats))
        .route("/api/runtime/learning/train", post(learning_train))
        .route("/api/runtime/learning/predict", post(learning_predict))
        .route(
            "/api/runtime/learning/predict-quality",
            post(quality_predict),
        )
        // Prompt Evolution
        .route("/api/runtime/evo/init", post(evo_init))
        .route("/api/runtime/evo/select", post(evo_select))
        .route("/api/runtime/evo/evolve", post(evo_evolve))
        .route("/api/runtime/evo/status", get(evo_status))
        // Meta-Learning
        .route("/api/runtime/meta/analyze", post(meta_analyze))
        .route("/api/runtime/meta/status", get(meta_status))
        .route("/api/runtime/meta/approve", post(meta_approve))
        .route("/api/runtime/meta/reject", post(meta_reject))
        .route("/api/runtime/meta/ab-create", post(meta_ab_create))
        .route("/api/runtime/meta/ab-eval", post(meta_ab_eval))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StatusQuery {
    workdir: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AgentsQuery {
    workdir: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RuntimeMetricsQuery {
    workdir: Option<String>,
    limit: Option<usize>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ScalingStatusQuery {
    workdir: Option<String>,
    chief_group_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CycleReportQuery {
    workdir: Option<String>,
    work_id: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExperienceStatsQuery {
    workdir: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ExperienceTimelineQuery {
    workdir: Option<String>,
    days: Option<usize>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct NextDirectiveSuggestionQuery {
    workdir: Option<String>,
}

#[derive(Debug)]
struct ApiError {
    source: ApplicationError,
}

fn status_for_error_kind(kind: ApplicationErrorKind) -> StatusCode {
    match kind {
        ApplicationErrorKind::Validation => StatusCode::BAD_REQUEST,
        ApplicationErrorKind::Forbidden => StatusCode::FORBIDDEN,
        ApplicationErrorKind::NotFound => StatusCode::NOT_FOUND,
        ApplicationErrorKind::Internal => StatusCode::INTERNAL_SERVER_ERROR,
    }
}

impl From<ApplicationError> for ApiError {
    fn from(source: ApplicationError) -> Self {
        Self { source }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = status_for_error_kind(self.source.kind());

        (
            status,
            Json(json!({
                "errorCode": self.source.error_code(),
                "message": self.source.to_string(),
            })),
        )
            .into_response()
    }
}

async fn health() -> Json<serde_json::Value> {
    Json(json!({
        "ok": true,
        "now": Utc::now().to_rfc3339(),
    }))
}

async fn status(
    State(state): State<AppState>,
    Query(query): Query<StatusQuery>,
) -> Result<Json<RuntimeSnapshot>, ApiError> {
    let workdir = match query.workdir {
        Some(value) => value,
        None => state
            .runtime_service
            .current_workdir()
            .await
            .ok_or_else(|| ApplicationError::Validation("workdir를 지정해 주세요.".to_string()))?,
    };

    let snapshot = state.runtime_service.status(workdir).await?;
    Ok(Json(snapshot))
}

async fn init(
    State(state): State<AppState>,
    Json(request): Json<WorkdirRequest>,
) -> Result<Json<RuntimeSnapshot>, ApiError> {
    let workdir = extract_required_string(request.workdir, "workdir를 지정해 주세요.")?;
    let reset_mode = match request.reset_mode.as_deref() {
        Some("hard") => ResetMode::Hard,
        Some("soft") => ResetMode::Soft,
        Some("none") => ResetMode::None,
        // 하위 호환: reset=true → Hard
        _ => match request.reset {
            Some(true) => ResetMode::Hard,
            _ => ResetMode::None,
        },
    };
    let snapshot = state.runtime_service.init(workdir, reset_mode).await?;
    Ok(Json(snapshot))
}

async fn start(
    State(state): State<AppState>,
    Json(request): Json<WorkdirRequest>,
) -> Result<Json<RuntimeSnapshot>, ApiError> {
    let workdir = extract_required_workdir(request)?;
    let snapshot = state.runtime_service.start(workdir).await?;
    Ok(Json(snapshot))
}

async fn stop(
    State(state): State<AppState>,
    Json(request): Json<WorkdirRequest>,
) -> Result<Json<RuntimeSnapshot>, ApiError> {
    let snapshot = state.runtime_service.stop(request.workdir).await?;
    Ok(Json(snapshot))
}

async fn providers(State(state): State<AppState>) -> Json<RuntimeProvidersResponse> {
    Json(state.runtime_service.providers())
}

async fn operating_mode(
    State(state): State<AppState>,
    Query(query): Query<AgentsQuery>,
) -> Result<Json<RuntimeOperatingModeResponse>, ApiError> {
    let workdir = extract_required_string(query.workdir, "workdir를 지정해 주세요.")?;
    let response = state.runtime_service.operating_mode(workdir).await?;
    Ok(Json(response))
}

async fn save_operating_mode(
    State(state): State<AppState>,
    Json(request): Json<RuntimeOperatingModeRequest>,
) -> Result<Json<RuntimeOperatingModeResponse>, ApiError> {
    let workdir = extract_required_string(request.workdir, "workdir를 지정해 주세요.")?;
    let operating_mode =
        extract_required_string(request.operating_mode, "operatingMode를 지정해 주세요.")?;
    let response = state
        .runtime_service
        .save_operating_mode(workdir, operating_mode)
        .await?;
    Ok(Json(response))
}

async fn runtime_metrics(
    State(state): State<AppState>,
    Query(query): Query<RuntimeMetricsQuery>,
) -> Result<Json<RuntimeMetricsResponse>, ApiError> {
    let workdir = extract_required_string(query.workdir, "workdir를 지정해 주세요.")?;
    let response = state
        .runtime_service
        .metrics_events(workdir, query.limit.unwrap_or(200))
        .await?;
    Ok(Json(response))
}

async fn preview_member_score_policy(
    State(state): State<AppState>,
    Json(request): Json<RuntimeMemberScorePolicyPreviewRequest>,
) -> Result<Json<RuntimeMemberScorePolicyPreviewResponse>, ApiError> {
    let workdir = extract_required_string(request.workdir, "workdir를 지정해 주세요.")?;
    let response = state
        .runtime_service
        .preview_member_score_policy(workdir, request.policy)
        .await?;
    Ok(Json(response))
}

async fn approve_member_score_policy(
    State(state): State<AppState>,
    Json(request): Json<RuntimeMemberScorePolicyApproveRequest>,
) -> Result<Json<RuntimeMemberScorePolicyApproveResponse>, ApiError> {
    let workdir = extract_required_string(request.workdir, "workdir를 지정해 주세요.")?;
    let response = state
        .runtime_service
        .approve_member_score_policy(workdir, request.policy)
        .await?;
    Ok(Json(response))
}

async fn apply_member_score_policy(
    State(state): State<AppState>,
    Json(request): Json<RuntimeMemberScorePolicyApplyRequest>,
) -> Result<Json<RuntimeMemberScorePolicyApplyResponse>, ApiError> {
    let workdir = extract_required_string(request.workdir, "workdir를 지정해 주세요.")?;
    let response = state
        .runtime_service
        .apply_member_score_policy(
            workdir,
            request.policy,
            request.approval_id,
            request.force.unwrap_or(false),
        )
        .await?;
    Ok(Json(response))
}

async fn rollback_member_score_policy(
    State(state): State<AppState>,
    Json(request): Json<RuntimeMemberScorePolicyRollbackRequest>,
) -> Result<Json<RuntimeMemberScorePolicyRollbackResponse>, ApiError> {
    let workdir = extract_required_string(request.workdir, "workdir를 지정해 주세요.")?;
    let response = state
        .runtime_service
        .rollback_member_score_policy(workdir, request.note)
        .await?;
    Ok(Json(response))
}

async fn agent_guidelines(
    State(state): State<AppState>,
    Query(query): Query<AgentsQuery>,
) -> Result<Json<RuntimeAgentGuidelinesResponse>, ApiError> {
    let workdir = extract_required_string(query.workdir, "workdir를 지정해 주세요.")?;
    let guidelines = state.runtime_service.agent_guidelines(workdir).await?;
    Ok(Json(guidelines))
}

async fn org_chart(
    State(state): State<AppState>,
    Query(query): Query<AgentsQuery>,
) -> Result<Json<RuntimeOrgChartResponse>, ApiError> {
    let workdir = extract_required_string(query.workdir, "workdir를 지정해 주세요.")?;
    let response = state.runtime_service.org_chart(workdir).await?;
    Ok(Json(response))
}

async fn create_directive(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<RuntimeDirectiveRequest>,
) -> Result<Json<RuntimeDirectiveResponse>, ApiError> {
    verify_ceo_role(&headers)?;
    let workdir = extract_required_string(request.workdir, "workdir를 지정해 주세요.")?;
    let instruction = extract_required_string(request.instruction, "instruction을 지정해 주세요.")?;
    let priority = extract_required_string(request.priority, "priority를 지정해 주세요.")?;
    let risk_level = extract_required_string(request.risk_level, "riskLevel을 지정해 주세요.")?;
    let actor = headers
        .get(USER_APPROVAL_ACTOR_HEADER)
        .and_then(|value| value.to_str().ok())
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "ceo-user".to_string());

    let response = state
        .runtime_service
        .submit_directive(
            workdir,
            actor,
            instruction,
            priority,
            request.operating_mode,
            risk_level,
            request.target_chiefs,
            request.due_by,
        )
        .await?;
    Ok(Json(response))
}

async fn directive_status(
    State(state): State<AppState>,
    Path(directive_id): Path<String>,
    Query(query): Query<StatusQuery>,
) -> Result<Json<RuntimeDirectiveStatusResponse>, ApiError> {
    let workdir = extract_required_string(query.workdir, "workdir를 지정해 주세요.")?;
    let response = state
        .runtime_service
        .directive_status(workdir, directive_id)
        .await?;
    Ok(Json(response))
}

async fn create_directive_draft(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<RuntimeDirectiveDraftRequest>,
) -> Result<Json<RuntimeDirectiveDraftResponse>, ApiError> {
    verify_ceo_role(&headers)?;
    let workdir = extract_required_string(request.workdir, "workdir를 지정해 주세요.")?;
    let instruction = extract_required_string(request.instruction, "instruction을 지정해 주세요.")?;
    let response = state
        .runtime_service
        .draft_directive(
            workdir,
            instruction,
            request.operating_mode,
            request.risk_level,
        )
        .await?;
    Ok(Json(response))
}

async fn scaling_policy(
    State(state): State<AppState>,
    Query(query): Query<AgentsQuery>,
) -> Result<Json<RuntimeScalingPolicyResponse>, ApiError> {
    let workdir = extract_required_string(query.workdir, "workdir를 지정해 주세요.")?;
    let response = state.runtime_service.scaling_policy(workdir).await?;
    Ok(Json(response))
}

async fn save_scaling_policy(
    State(state): State<AppState>,
    Json(request): Json<RuntimeScalingPolicyRequest>,
) -> Result<Json<RuntimeScalingPolicySaveResponse>, ApiError> {
    let workdir = extract_required_string(request.workdir, "workdir를 지정해 주세요.")?;
    let min_members = request
        .min_members
        .ok_or_else(|| ApplicationError::Validation("minMembers를 지정해 주세요.".to_string()))?;
    let max_members = request
        .max_members
        .ok_or_else(|| ApplicationError::Validation("maxMembers를 지정해 주세요.".to_string()))?;
    let target_throughput_per_member = request.target_throughput_per_member.ok_or_else(|| {
        ApplicationError::Validation("targetThroughputPerMember를 지정해 주세요.".to_string())
    })?;
    let evaluation_interval_sec = request.evaluation_interval_sec.ok_or_else(|| {
        ApplicationError::Validation("evaluationIntervalSec를 지정해 주세요.".to_string())
    })?;
    let cooldown_sec = request
        .cooldown_sec
        .ok_or_else(|| ApplicationError::Validation("cooldownSec를 지정해 주세요.".to_string()))?;

    let response = state
        .runtime_service
        .save_scaling_policy(
            workdir,
            min_members,
            max_members,
            target_throughput_per_member,
            evaluation_interval_sec,
            cooldown_sec,
        )
        .await?;
    Ok(Json(response))
}

async fn scaling_status(
    State(state): State<AppState>,
    Query(query): Query<ScalingStatusQuery>,
) -> Result<Json<RuntimeScalingStatusResponse>, ApiError> {
    let workdir = extract_required_string(query.workdir, "workdir를 지정해 주세요.")?;
    let response = state
        .runtime_service
        .scaling_status(workdir, query.chief_group_id)
        .await?;
    Ok(Json(response))
}

async fn reconcile_scaling(
    State(state): State<AppState>,
    Json(request): Json<RuntimeScalingReconcileRequest>,
) -> Result<Json<RuntimeScalingReconcileResponse>, ApiError> {
    let workdir = extract_required_string(request.workdir, "workdir를 지정해 주세요.")?;
    let response = state
        .runtime_service
        .reconcile_scaling(workdir, request.chief_group_id, request.reason)
        .await?;
    Ok(Json(response))
}

async fn validate_approval(
    State(state): State<AppState>,
    Json(request): Json<RuntimeApprovalValidateRequest>,
) -> Result<Json<RuntimeApprovalValidateResponse>, ApiError> {
    let workdir = extract_required_string(request.workdir, "workdir를 지정해 주세요.")?;
    let work_id = extract_required_string(request.work_id, "workId를 지정해 주세요.")?;
    let from_stage = extract_required_string(request.from_stage, "fromStage를 지정해 주세요.")?;
    let to_stage = extract_required_string(request.to_stage, "toStage를 지정해 주세요.")?;
    let approver_agent_id = extract_required_string(
        request.approver_agent_id,
        "approverAgentId를 지정해 주세요.",
    )?;

    let response = state
        .runtime_service
        .validate_approval(
            workdir,
            work_id,
            from_stage,
            to_stage,
            approver_agent_id,
            request.risk_level,
        )
        .await?;
    Ok(Json(response))
}

async fn receive_agent_message(
    State(state): State<AppState>,
    Json(request): Json<RuntimeAgentMessageRequest>,
) -> Result<Json<RuntimeAgentMessageResponse>, ApiError> {
    let workdir = extract_required_string(request.workdir, "workdir를 지정해 주세요.")?;
    let work_id = extract_required_string(request.work_id, "workId를 지정해 주세요.")?;
    let from_agent = extract_required_string(request.from_agent, "fromAgent를 지정해 주세요.")?;
    let to_agent = extract_required_string(request.to_agent, "toAgent를 지정해 주세요.")?;
    let channel = extract_required_string(request.channel, "channel을 지정해 주세요.")?;
    let operating_mode =
        extract_required_string(request.operating_mode, "operatingMode를 지정해 주세요.")?;
    let risk_level = extract_required_string(request.risk_level, "riskLevel을 지정해 주세요.")?;
    let summary = extract_required_string(request.summary, "summary를 지정해 주세요.")?;
    let required_action =
        extract_required_string(request.required_action, "requiredAction을 지정해 주세요.")?;
    let required_approver = extract_required_string(
        request.required_approver,
        "requiredApprover를 지정해 주세요.",
    )?;
    let due_by = extract_required_string(request.due_by, "dueBy를 지정해 주세요.")?;

    let response = state
        .runtime_service
        .receive_agent_message(
            workdir,
            work_id,
            from_agent,
            to_agent,
            channel,
            operating_mode,
            risk_level,
            summary,
            required_action,
            required_approver,
            due_by,
        )
        .await?;
    Ok(Json(response))
}

async fn record_user_approval(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(request): Json<RuntimeUserApprovalRequest>,
) -> Result<Json<RuntimeUserApprovalResponse>, ApiError> {
    verify_ceo_role(&headers)?;
    let workdir = extract_required_string(request.workdir, "workdir를 지정해 주세요.")?;
    let work_id = extract_required_string(request.work_id, "workId를 지정해 주세요.")?;
    let transition_key =
        extract_required_string(request.transition_key, "transitionKey를 지정해 주세요.")?;
    let approved = extract_required_bool(request.approved, "approved를 지정해 주세요.")?;
    let actor = verify_user_approval_actor(&headers)?;

    let response = state
        .runtime_service
        .record_user_approval(
            workdir,
            work_id,
            transition_key,
            approved,
            actor,
            request.note,
        )
        .await?;
    Ok(Json(response))
}

async fn settings(
    State(state): State<AppState>,
) -> Result<Json<RuntimeSettingsResponse>, ApiError> {
    let settings = state.runtime_service.settings().await?;
    Ok(Json(settings))
}

async fn save_settings(
    State(state): State<AppState>,
    Json(request): Json<RuntimeSettingsRequest>,
) -> Result<Json<RuntimeSettingsResponse>, ApiError> {
    let settings = state
        .runtime_service
        .save_settings(request.workdir, request.workdirs, request.execution)
        .await?;
    Ok(Json(settings))
}

async fn worktrees(
    State(state): State<AppState>,
    Query(query): Query<AgentsQuery>,
) -> Result<Json<RuntimeWorktreesResponse>, ApiError> {
    let workdir = extract_required_string(query.workdir, "workdir를 지정해 주세요.")?;
    let response = state.runtime_service.worktrees(workdir).await?;
    Ok(Json(response))
}

async fn delete_worktrees(
    State(state): State<AppState>,
    Json(request): Json<RuntimeWorktreeDeleteRequest>,
) -> Result<Json<RuntimeWorktreeDeleteResponse>, ApiError> {
    let workdir = extract_required_string(request.workdir, "workdir를 지정해 주세요.")?;
    let response = state
        .runtime_service
        .delete_worktrees(workdir, request.key, request.all.unwrap_or(false))
        .await?;
    Ok(Json(response))
}

async fn list_agents(
    State(state): State<AppState>,
    Query(query): Query<AgentsQuery>,
) -> Result<Json<Vec<RuntimeUserAgent>>, ApiError> {
    let workdir = extract_required_string(query.workdir, "workdir를 지정해 주세요.")?;
    let agents = state.runtime_service.list_agents(workdir).await?;
    Ok(Json(agents))
}

async fn agent_layout(
    State(state): State<AppState>,
    Query(query): Query<AgentsQuery>,
) -> Result<Json<RuntimeUserLayout>, ApiError> {
    let workdir = extract_required_string(query.workdir, "workdir를 지정해 주세요.")?;
    let layout = state.runtime_service.agent_layout(workdir).await?;
    Ok(Json(layout))
}

async fn save_agent_layout(
    State(state): State<AppState>,
    Json(request): Json<RuntimeSaveAgentLayoutRequest>,
) -> Result<Json<RuntimeUserLayout>, ApiError> {
    let workdir = extract_required_string(request.workdir, "workdir를 지정해 주세요.")?;
    let layout = RuntimeUserLayout {
        positions: request.positions,
        sizes: request.sizes,
        zoom: request.zoom,
    };
    let saved = state
        .runtime_service
        .save_agent_layout(workdir, layout)
        .await?;
    Ok(Json(saved))
}

async fn create_agent(
    State(state): State<AppState>,
    Json(request): Json<RuntimeCreateAgentRequest>,
) -> Result<Json<RuntimeUserAgent>, ApiError> {
    let workdir = extract_required_string(request.workdir, "workdir를 지정해 주세요.")?;
    let agent_type = extract_required_string(request.agent_type, "type을 지정해 주세요.")?;
    let display_name =
        extract_required_string(request.display_name, "displayName을 지정해 주세요.")?;
    let persona_summary =
        extract_required_string(request.persona_summary, "personaSummary를 지정해 주세요.")?;
    let org_level = extract_required_string(request.org_level, "orgLevel을 지정해 주세요.")?;
    let role_name = extract_required_string(request.role_name, "roleName을 지정해 주세요.")?;
    let primary_goal =
        extract_required_string(request.primary_goal, "primaryGoal을 지정해 주세요.")?;

    let agent = state
        .runtime_service
        .create_agent(CreateAgentInput {
            workdir,
            agent_type,
            display_name,
            persona_summary,
            org_level,
            role_name,
            primary_goal,
            reports_to: request.reports_to,
            tone: request.tone,
            strengths: request.strengths,
            limitations: request.limitations,
            primary_kpis: request.primary_kpis,
            model_override: request.model_override, // Phase 59
            domain: request.domain,                 // P4
        })
        .await?;
    Ok(Json(agent))
}

async fn update_agent(
    State(state): State<AppState>,
    Path(agent_id): Path<String>,
    Json(request): Json<RuntimeUpdateAgentRequest>,
) -> Result<Json<RuntimeUserAgent>, ApiError> {
    let workdir = extract_required_string(request.workdir, "workdir를 지정해 주세요.")?;
    let agent = state
        .runtime_service
        .update_agent(UpdateAgentInput {
            workdir,
            agent_id,
            agent_type: request.agent_type,
            display_name: request.display_name,
            persona_summary: request.persona_summary,
            org_level: request.org_level,
            role_name: request.role_name,
            primary_goal: request.primary_goal,
            reports_to: request.reports_to,
            tone: request.tone,
            strengths: request.strengths,
            limitations: request.limitations,
            primary_kpis: request.primary_kpis,
            model_override: request.model_override, // Phase 59
            domain: request.domain,                 // P4
        })
        .await?;
    Ok(Json(agent))
}

async fn delete_agent(
    State(state): State<AppState>,
    Path(agent_id): Path<String>,
    Query(query): Query<AgentsQuery>,
) -> Result<StatusCode, ApiError> {
    let workdir = extract_required_string(query.workdir, "workdir를 지정해 주세요.")?;
    state
        .runtime_service
        .delete_agent(workdir, agent_id)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn command(
    State(state): State<AppState>,
    Json(request): Json<RuntimeCommandRequest>,
) -> Result<Json<RuntimeCommandResponse>, ApiError> {
    let workdir = extract_required_string(request.workdir, "workdir를 지정해 주세요.")?;
    let agent = extract_required_string(request.agent, "agent를 지정해 주세요.")?;
    let provider = request.provider.unwrap_or_else(|| agent.clone());
    let language = request.language;
    if provider.trim().is_empty() {
        return Err(ApplicationError::Validation("provider를 지정해 주세요.".to_string()).into());
    }
    let command = extract_required_string(request.command, "command를 지정해 주세요.")?;

    let response = state
        .runtime_service
        .command(workdir, agent, provider, language, command)
        .await?;
    Ok(Json(response))
}

async fn cancel_command(
    State(state): State<AppState>,
    Json(request): Json<RuntimeCommandCancelRequest>,
) -> Result<Json<RuntimeCommandResponse>, ApiError> {
    let workdir = extract_required_string(request.workdir, "workdir를 지정해 주세요.")?;
    let agent = extract_required_string(request.agent, "agent를 지정해 주세요.")?;
    let request_id = extract_required_string(request.request_id, "requestId를 지정해 주세요.")?;

    let response = state
        .runtime_service
        .cancel_command(workdir, agent, request_id)
        .await?;
    Ok(Json(response))
}

async fn pause_task(
    State(state): State<AppState>,
    Json(request): Json<RuntimeTaskActionRequest>,
) -> Result<Json<RuntimeSnapshot>, ApiError> {
    let workdir = extract_required_string(request.workdir, "workdir를 지정해 주세요.")?;
    let work_id = extract_required_string(request.work_id, "workId를 지정해 주세요.")?;
    let snapshot = state.runtime_service.pause_task(workdir, work_id).await?;
    Ok(Json(snapshot))
}

async fn resume_task(
    State(state): State<AppState>,
    Json(request): Json<RuntimeTaskActionRequest>,
) -> Result<Json<RuntimeSnapshot>, ApiError> {
    let workdir = extract_required_string(request.workdir, "workdir를 지정해 주세요.")?;
    let work_id = extract_required_string(request.work_id, "workId를 지정해 주세요.")?;
    let snapshot = state.runtime_service.resume_task(workdir, work_id).await?;
    Ok(Json(snapshot))
}

async fn retry_task(
    State(state): State<AppState>,
    Json(request): Json<RuntimeTaskActionRequest>,
) -> Result<Json<RuntimeSnapshot>, ApiError> {
    let workdir = extract_required_string(request.workdir, "workdir를 지정해 주세요.")?;
    let work_id = extract_required_string(request.work_id, "workId를 지정해 주세요.")?;
    let snapshot = state.runtime_service.retry_task(workdir, work_id).await?;
    Ok(Json(snapshot))
}

async fn delete_task(
    State(state): State<AppState>,
    Json(request): Json<RuntimeTaskActionRequest>,
) -> Result<Json<RuntimeSnapshot>, ApiError> {
    let workdir = extract_required_string(request.workdir, "workdir를 지정해 주세요.")?;
    let work_id = extract_required_string(request.work_id, "workId를 지정해 주세요.")?;
    let snapshot = state.runtime_service.delete_task(workdir, work_id).await?;
    Ok(Json(snapshot))
}

// --- Team Templates ---

async fn list_team_templates(State(state): State<AppState>) -> Json<serde_json::Value> {
    let response = state.runtime_service.list_team_templates();
    Json(serde_json::to_value(response).unwrap_or_default())
}

async fn recommend_team_templates(
    State(state): State<AppState>,
    Query(query): Query<AgentsQuery>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let workdir = extract_required_string(query.workdir, "workdir를 지정해 주세요.")?;
    let response = state
        .runtime_service
        .recommend_team_templates(workdir)
        .await?;
    Ok(Json(serde_json::to_value(response).unwrap_or_default()))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct GenerateTeamRequest {
    instruction: Option<String>,
}

async fn generate_team(
    State(state): State<AppState>,
    Json(request): Json<GenerateTeamRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let instruction = extract_required_string(request.instruction, "instruction을 지정해 주세요.")?;
    let response = state.runtime_service.generate_team(instruction).await?;
    Ok(Json(serde_json::to_value(response).unwrap_or_default()))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DeployTeamTemplateRequest {
    workdir: Option<String>,
    template_id: Option<String>,
    #[serde(default)]
    replace_existing: Option<bool>,
}

async fn deploy_team_template(
    State(state): State<AppState>,
    Json(request): Json<DeployTeamTemplateRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let workdir = extract_required_string(request.workdir, "workdir를 지정해 주세요.")?;
    let template_id = extract_required_string(request.template_id, "templateId를 지정해 주세요.")?;
    let replace = request.replace_existing.unwrap_or(true);
    let response = state
        .runtime_service
        .deploy_team_template(workdir, template_id, replace)
        .await?;
    Ok(Json(serde_json::to_value(response).unwrap_or_default()))
}

// --- Auto-compose ---

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AutoComposeTeamRequest {
    workdir: Option<String>,
    #[serde(default)]
    replace_existing: Option<bool>,
    #[serde(default)]
    preview_only: Option<bool>,
}

async fn auto_compose_team(
    State(state): State<AppState>,
    Json(request): Json<AutoComposeTeamRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let workdir = extract_required_string(request.workdir, "workdir를 지정해 주세요.")?;
    let replace = request.replace_existing.unwrap_or(true);
    let preview = request.preview_only.unwrap_or(false);
    let response = state
        .runtime_service
        .auto_compose_team(workdir, replace, preview)
        .await?;
    Ok(Json(response))
}

// --- Team Export/Import ---

async fn export_agents(
    State(state): State<AppState>,
    Query(query): Query<AgentsQuery>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let workdir = extract_required_string(query.workdir, "workdir를 지정해 주세요.")?;
    let agents = state.runtime_service.export_agents(workdir).await?;
    Ok(Json(serde_json::to_value(agents).unwrap_or_default()))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ImportAgentsRequest {
    workdir: Option<String>,
    agents: Option<Vec<RuntimeUserAgent>>,
    #[serde(default)]
    replace_existing: Option<bool>,
}

async fn import_agents(
    State(state): State<AppState>,
    Json(request): Json<ImportAgentsRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let workdir = extract_required_string(request.workdir, "workdir를 지정해 주세요.")?;
    let agents = request
        .agents
        .ok_or_else(|| ApplicationError::Validation("agents를 지정해 주세요.".to_string()))?;
    let replace = request.replace_existing.unwrap_or(true);
    let response = state
        .runtime_service
        .import_agents(workdir, agents, replace)
        .await?;
    Ok(Json(serde_json::to_value(response).unwrap_or_default()))
}

/// Migrate agents for an existing workdir (chief→orchestrator, lead/member→worker).
async fn migrate_agents(
    State(state): State<AppState>,
    Json(request): Json<WorkdirRequest>,
) -> Result<Json<RuntimeMigrateAgentsResponse>, ApiError> {
    let workdir = extract_required_string(request.workdir, "workdir를 지정해 주세요.")?;
    let response = state.runtime_service.migrate_agents(workdir).await?;
    Ok(Json(response))
}

/// Phase 57: Pause the runtime loop for a workdir.
async fn pause_runtime(
    State(state): State<AppState>,
    Json(request): Json<RuntimeTaskActionRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let workdir = extract_required_string(request.workdir, "workdir를 지정해 주세요.")?;
    state.runtime_service.pause_runtime(workdir).await?;
    Ok(Json(json!({ "ok": true, "status": "paused" })))
}

/// Phase 57: Resume the runtime loop for a workdir.
async fn resume_runtime(
    State(state): State<AppState>,
    Json(request): Json<RuntimeTaskActionRequest>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let workdir = extract_required_string(request.workdir, "workdir를 지정해 주세요.")?;
    state.runtime_service.resume_runtime(workdir).await?;
    Ok(Json(json!({ "ok": true, "status": "resumed" })))
}

async fn latest_logs(
    State(state): State<AppState>,
    Query(query): Query<StatusQuery>,
) -> Result<String, ApiError> {
    let workdir = extract_required_string(query.workdir, "workdir를 지정해 주세요.")?;
    let content = state.runtime_service.get_latest_logs(workdir).await?;
    Ok(content)
}

async fn cycle_report(
    State(state): State<AppState>,
    Query(query): Query<CycleReportQuery>,
) -> Result<Json<RuntimeCycleReportResponse>, ApiError> {
    let workdir = extract_required_string(query.workdir, "workdir를 지정해 주세요.")?;
    let work_id = extract_required_string(query.work_id, "workId를 지정해 주세요.")?;
    let report = state
        .runtime_service
        .get_cycle_report(workdir, work_id)
        .await?;
    Ok(Json(report))
}

/// Phase 57: 사이클 보고서 마크다운 파일 다운로드 (`Content-Disposition: attachment`).
async fn cycle_report_export(
    State(state): State<AppState>,
    Query(query): Query<CycleReportQuery>,
) -> Result<Response, ApiError> {
    let workdir = extract_required_string(query.workdir, "workdir를 지정해 주세요.")?;
    let work_id = extract_required_string(query.work_id, "workId를 지정해 주세요.")?;
    let report = state
        .runtime_service
        .get_cycle_report(workdir, work_id.clone())
        .await?;

    if !report.has_report {
        return Err(ApplicationError::NotFound("보고서가 아직 없습니다.".to_string()).into());
    }

    let filename = if report.file_name.is_empty() {
        format!("report-{}.md", &work_id[..8.min(work_id.len())])
    } else {
        report.file_name.clone()
    };
    let content = report.content.clone();

    let mut headers = HeaderMap::new();
    headers.insert(
        axum::http::header::CONTENT_TYPE,
        HeaderValue::from_static("text/markdown; charset=utf-8"),
    );
    let content_disposition = HeaderValue::from_str(&format!(
        "attachment; filename=\"{}\"",
        sanitize_ascii_filename(&filename)
    ))
    .map_err(|error| ApplicationError::Runtime(format!("응답 헤더 생성 실패: {error}")))?;
    headers.insert(axum::http::header::CONTENT_DISPOSITION, content_disposition);

    Ok((headers, content).into_response())
}

fn sanitize_ascii_filename(filename: &str) -> String {
    let mut sanitized = String::with_capacity(filename.len());
    for ch in filename.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-') {
            sanitized.push(ch);
        } else {
            sanitized.push('_');
        }
    }
    if sanitized.is_empty() {
        "cycle-report.md".to_string()
    } else {
        sanitized
    }
}

async fn experience_stats(
    State(state): State<AppState>,
    Query(query): Query<ExperienceStatsQuery>,
) -> Result<Json<RuntimeExperienceStatsResponse>, ApiError> {
    let workdir = extract_required_string(query.workdir, "workdir를 지정해 주세요.")?;
    let stats = state.runtime_service.get_experience_stats(workdir).await?;
    Ok(Json(stats))
}

async fn learning_extract(
    State(state): State<AppState>,
    Json(body): Json<StatusQuery>,
) -> Result<Json<RuntimeLearningExtractResponse>, ApiError> {
    let workdir = extract_required_string(body.workdir, "workdir를 지정해 주세요.")?;
    let result = state
        .runtime_service
        .trigger_learning_extract(workdir)
        .await?;
    Ok(Json(result))
}

async fn learning_stats(
    State(state): State<AppState>,
    Query(query): Query<StatusQuery>,
) -> Result<Json<RuntimeLearningStatsResponse>, ApiError> {
    let workdir = extract_required_string(query.workdir, "workdir를 지정해 주세요.")?;
    let result = state.runtime_service.get_learning_stats(workdir).await?;
    Ok(Json(result))
}

async fn learning_train(
    State(state): State<AppState>,
    Json(body): Json<RuntimeLearningTrainRequest>,
) -> Result<Json<RuntimeLearningTrainResponse>, ApiError> {
    let workdir = extract_required_string(body.workdir, "workdir를 지정해 주세요.")?;
    let timesteps = body.timesteps.unwrap_or(10_000);
    let result = state
        .runtime_service
        .trigger_learning_train(workdir, timesteps)
        .await?;
    Ok(Json(result))
}

async fn learning_predict(
    State(state): State<AppState>,
    Json(body): Json<RuntimeLearningPredictRequest>,
) -> Result<Json<RuntimeLearningPredictResponse>, ApiError> {
    let workdir = extract_required_string(body.workdir, "workdir를 지정해 주세요.")?;
    let result = state
        .runtime_service
        .get_learning_predict(workdir, body.state)
        .await?;
    Ok(Json(result))
}

async fn quality_predict(
    State(state): State<AppState>,
    Json(body): Json<RuntimeQualityPredictRequest>,
) -> Result<Json<RuntimeQualityPredictResponse>, ApiError> {
    let workdir = extract_required_string(body.workdir, "workdir를 지정해 주세요.")?;
    let result = state
        .runtime_service
        .predict_quality(workdir, body.state)
        .await?;
    Ok(Json(result))
}

// ── Prompt Evolution handlers ─────────────────────────────────────────────────

async fn evo_init(
    State(state): State<AppState>,
    Json(body): Json<RuntimeEvoInitRequest>,
) -> Result<Json<RuntimeEvoInitResponse>, ApiError> {
    let workdir = extract_required_string(body.workdir, "workdir를 지정해 주세요.")?;
    let result = state
        .runtime_service
        .evo_init(workdir, body.pop_size)
        .await?;
    Ok(Json(result))
}

async fn evo_select(
    State(state): State<AppState>,
    Json(body): Json<RuntimeEvoSelectRequest>,
) -> Result<Json<RuntimeEvoSelectResponse>, ApiError> {
    let workdir = extract_required_string(body.workdir, "workdir를 지정해 주세요.")?;
    let result = state
        .runtime_service
        .evo_select(workdir, body.work_id, body.epsilon)
        .await?;
    Ok(Json(result))
}

async fn evo_evolve(
    State(state): State<AppState>,
    Json(body): Json<WorkdirRequest>,
) -> Result<Json<RuntimeEvoEvolveResponse>, ApiError> {
    let workdir = extract_required_string(body.workdir, "workdir를 지정해 주세요.")?;
    let result = state.runtime_service.evo_evolve(workdir).await?;
    Ok(Json(result))
}

async fn evo_status(
    State(state): State<AppState>,
    Query(query): Query<StatusQuery>,
) -> Result<Json<RuntimeEvoStatusResponse>, ApiError> {
    let workdir = extract_required_string(query.workdir, "workdir를 지정해 주세요.")?;
    let result = state.runtime_service.evo_status(workdir).await?;
    Ok(Json(result))
}

// ── Meta-Learning handlers ───────────────────────────────────────────────────

async fn meta_analyze(
    State(state): State<AppState>,
    Json(body): Json<WorkdirRequest>,
) -> Result<Json<RuntimeMetaAnalyzeResponse>, ApiError> {
    let workdir = extract_required_string(body.workdir, "workdir를 지정해 주세요.")?;
    let result = state.runtime_service.meta_analyze(workdir).await?;
    Ok(Json(result))
}

async fn meta_status(
    State(state): State<AppState>,
    Query(query): Query<StatusQuery>,
) -> Result<Json<RuntimeMetaStatusResponse>, ApiError> {
    let workdir = extract_required_string(query.workdir, "workdir를 지정해 주세요.")?;
    let result = state.runtime_service.meta_status(workdir).await?;
    Ok(Json(result))
}

async fn meta_approve(
    State(state): State<AppState>,
    Json(body): Json<RuntimeMetaApproveRequest>,
) -> Result<Json<RuntimeMetaApproveResponse>, ApiError> {
    let workdir = extract_required_string(body.workdir, "workdir를 지정해 주세요.")?;
    let result = state
        .runtime_service
        .meta_approve(workdir, body.directive_id)
        .await?;
    Ok(Json(result))
}

async fn meta_reject(
    State(state): State<AppState>,
    Json(body): Json<RuntimeMetaApproveRequest>,
) -> Result<Json<RuntimeMetaApproveResponse>, ApiError> {
    let workdir = extract_required_string(body.workdir, "workdir를 지정해 주세요.")?;
    let result = state
        .runtime_service
        .meta_reject(workdir, body.directive_id)
        .await?;
    Ok(Json(result))
}

async fn meta_ab_create(
    State(state): State<AppState>,
    Json(body): Json<RuntimeMetaABCreateRequest>,
) -> Result<Json<RuntimeMetaABResponse>, ApiError> {
    let workdir = extract_required_string(body.workdir, "workdir를 지정해 주세요.")?;
    let result = state
        .runtime_service
        .meta_ab_create(workdir, body.directive_id)
        .await?;
    Ok(Json(result))
}

async fn meta_ab_eval(
    State(state): State<AppState>,
    Json(body): Json<RuntimeMetaABEvalRequest>,
) -> Result<Json<RuntimeMetaABResponse>, ApiError> {
    let workdir = extract_required_string(body.workdir, "workdir를 지정해 주세요.")?;
    let result = state
        .runtime_service
        .meta_ab_eval(workdir, body.test_id)
        .await?;
    Ok(Json(result))
}

async fn experience_timeline(
    State(state): State<AppState>,
    Query(query): Query<ExperienceTimelineQuery>,
) -> Result<Json<RuntimeExperienceTimelineResponse>, ApiError> {
    let workdir = extract_required_string(query.workdir, "workdir를 지정해 주세요.")?;
    let days = query.days.unwrap_or(30);
    let timeline = state
        .runtime_service
        .get_experience_timeline(workdir, days)
        .await?;
    Ok(Json(timeline))
}

async fn next_directive_suggestion(
    State(state): State<AppState>,
    Query(query): Query<NextDirectiveSuggestionQuery>,
) -> Result<Json<RuntimeNextDirectiveSuggestionResponse>, ApiError> {
    let workdir = extract_required_string(query.workdir, "workdir를 지정해 주세요.")?;
    let suggestion = state
        .runtime_service
        .get_next_directive_suggestion(workdir)
        .await?;
    Ok(Json(suggestion))
}

// Phase 33: 에이전트 성능 히트맵
#[derive(Debug, serde::Deserialize)]
struct AgentHeatmapQuery {
    workdir: Option<String>,
}

async fn agent_heatmap(
    State(state): State<AppState>,
    Query(query): Query<AgentHeatmapQuery>,
) -> Result<Json<crate::application::dto::runtime::RuntimeAgentHeatmapResponse>, ApiError> {
    let workdir = extract_required_string(query.workdir, "workdir를 지정해 주세요.")?;
    let heatmap = state.runtime_service.get_agent_heatmap(workdir).await?;
    Ok(Json(heatmap))
}

// Phase 42: 사이클 완료율
#[derive(Debug, serde::Deserialize)]
struct CycleCompletionQuery {
    workdir: Option<String>,
}

async fn cycle_completion(
    State(state): State<AppState>,
    Query(query): Query<CycleCompletionQuery>,
) -> Result<Json<crate::application::dto::runtime::RuntimeCycleCompletionResponse>, ApiError> {
    let workdir = extract_required_string(query.workdir, "workdir를 지정해 주세요.")?;
    let result = state.runtime_service.get_cycle_completion(workdir).await?;
    Ok(Json(result))
}

// Phase 49: CEO 지시 이력
#[derive(Debug, serde::Deserialize)]
struct DirectiveHistoryQuery {
    workdir: Option<String>,
}

async fn directive_history(
    State(state): State<AppState>,
    Query(query): Query<DirectiveHistoryQuery>,
) -> Result<Json<crate::application::dto::runtime::RuntimeDirectiveHistoryResponse>, ApiError> {
    let workdir = extract_required_string(query.workdir, "workdir를 지정해 주세요.")?;
    let result = state.runtime_service.get_directive_history(workdir).await?;
    Ok(Json(result))
}

fn extract_required_workdir(request: WorkdirRequest) -> Result<String, ApiError> {
    extract_required_string(request.workdir, "workdir를 지정해 주세요.")
}

fn extract_required_string(value: Option<String>, message: &str) -> Result<String, ApiError> {
    let Some(value) = value else {
        return Err(ApplicationError::Validation(message.to_string()).into());
    };

    if value.trim().is_empty() {
        return Err(ApplicationError::Validation(message.to_string()).into());
    }

    Ok(value)
}

fn extract_required_bool(value: Option<bool>, message: &str) -> Result<bool, ApiError> {
    value.ok_or_else(|| ApplicationError::Validation(message.to_string()).into())
}

fn extract_required_header(
    headers: &HeaderMap,
    name: &str,
    message: &str,
) -> Result<String, ApiError> {
    let raw = headers
        .get(name)
        .ok_or_else(|| ApplicationError::Validation(message.to_string()))?;
    let value = raw
        .to_str()
        .map_err(|_| ApplicationError::Validation(message.to_string()))?
        .trim()
        .to_string();
    if value.is_empty() {
        return Err(ApplicationError::Validation(message.to_string()).into());
    }
    Ok(value)
}

fn verify_ceo_role(headers: &HeaderMap) -> Result<(), ApiError> {
    let role = extract_required_header(
        headers,
        USER_ROLE_HEADER,
        "x-agent-company-user-role 헤더를 지정해 주세요.",
    )?;
    if !role.eq_ignore_ascii_case("ceo") {
        return Err(ApplicationError::Forbidden(
            "CEO 역할만 directive를 등록할 수 있습니다.".to_string(),
        )
        .into());
    }

    Ok(())
}

fn verify_user_approval_actor(headers: &HeaderMap) -> Result<String, ApiError> {
    let actor = extract_required_header(
        headers,
        USER_APPROVAL_ACTOR_HEADER,
        "x-agent-company-user-id 헤더를 지정해 주세요.",
    )?;
    let configured_token = std::env::var(USER_APPROVAL_TOKEN_ENV)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());

    if let Some(configured_token) = configured_token {
        let token = extract_required_header(
            headers,
            USER_APPROVAL_TOKEN_HEADER,
            "x-agent-company-user-token 헤더를 지정해 주세요.",
        )?;
        if token != configured_token {
            return Err(ApplicationError::Validation(
                "사용자 승인 인증에 실패했습니다.".to_string(),
            )
            .into());
        }
    }

    Ok(actor)
}
