use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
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
            RuntimeCommandResponse, RuntimeCreateAgentRequest, RuntimeMetricsResponse,
            RuntimeOperatingModeRequest, RuntimeOperatingModeResponse, RuntimeOrgChartResponse,
            RuntimeProvidersResponse, RuntimeSaveAgentLayoutRequest, RuntimeSettingsRequest,
            RuntimeSettingsResponse, RuntimeSnapshot, RuntimeUpdateAgentRequest,
            RuntimeUserApprovalRequest, RuntimeUserApprovalResponse, WorkdirRequest,
        },
        errors::ApplicationError,
        ports::outbound::{RuntimeUserAgent, RuntimeUserLayout},
        usecases::runtime_control::{CreateAgentInput, UpdateAgentInput},
    },
    infrastructure::bootstrap::AppState,
};

const USER_APPROVAL_ACTOR_HEADER: &str = "x-agent-company-user-id";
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
        .route("/api/runtime/agent-guidelines", get(agent_guidelines))
        .route("/api/runtime/org-chart", get(org_chart))
        .route("/api/runtime/approval/validate", post(validate_approval))
        .route("/api/runtime/approval/user", post(record_user_approval))
        .route("/api/runtime/messages", post(receive_agent_message))
        .route("/api/runtime/settings", get(settings).post(save_settings))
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

#[derive(Debug)]
struct ApiError {
    source: ApplicationError,
}

impl From<ApplicationError> for ApiError {
    fn from(source: ApplicationError) -> Self {
        Self { source }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, error_code) = match &self.source {
            ApplicationError::Validation(_) => (StatusCode::BAD_REQUEST, "VALIDATION_ERROR"),
            ApplicationError::NotFound(_) => (StatusCode::NOT_FOUND, "NOT_FOUND"),
            ApplicationError::Io(_)
            | ApplicationError::Serialization(_)
            | ApplicationError::External(_)
            | ApplicationError::Runtime(_) => (StatusCode::INTERNAL_SERVER_ERROR, "INTERNAL_ERROR"),
        };

        (
            status,
            Json(json!({
                "errorCode": error_code,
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
    let snapshot = state
        .runtime_service
        .init(workdir, request.reset.unwrap_or(false))
        .await?;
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
        .save_settings(request.workdir, request.workdirs)
        .await?;
    Ok(Json(settings))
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

fn verify_user_approval_actor(headers: &HeaderMap) -> Result<String, ApiError> {
    let actor = extract_required_header(
        headers,
        USER_APPROVAL_ACTOR_HEADER,
        "x-agent-company-user-id 헤더를 지정해 주세요.",
    )?;
    let token = extract_required_header(
        headers,
        USER_APPROVAL_TOKEN_HEADER,
        "x-agent-company-user-token 헤더를 지정해 주세요.",
    )?;

    let configured_token = std::env::var(USER_APPROVAL_TOKEN_ENV).map_err(|_| {
        ApplicationError::Validation(
            "서버 사용자 승인 토큰이 설정되지 않았습니다. AGENT_COMPANY_USER_APPROVAL_TOKEN을 설정해 주세요."
                .to_string(),
        )
    })?;
    if configured_token.trim().is_empty() {
        return Err(ApplicationError::Validation(
            "서버 사용자 승인 토큰이 비어 있습니다. AGENT_COMPANY_USER_APPROVAL_TOKEN을 확인해 주세요."
                .to_string(),
        )
        .into());
    }

    if token != configured_token {
        return Err(
            ApplicationError::Validation("사용자 승인 인증에 실패했습니다.".to_string()).into(),
        );
    }

    Ok(actor)
}
