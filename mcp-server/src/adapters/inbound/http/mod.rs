use axum::{
    Json, Router,
    extract::{Query, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use chrono::Utc;
use serde::Deserialize;
use serde_json::json;

use crate::{
    application::{
        dto::runtime::{
            RuntimeCommandRequest, RuntimeCommandResponse, RuntimeProvidersResponse,
            RuntimeSettingsRequest, RuntimeSettingsResponse, RuntimeSnapshot, WorkdirRequest,
        },
        errors::ApplicationError,
    },
    infrastructure::bootstrap::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/runtime/health", get(health))
        .route("/api/runtime/status", get(status))
        .route("/api/runtime/init", post(init))
        .route("/api/runtime/start", post(start))
        .route("/api/runtime/stop", post(stop))
        .route("/api/runtime/providers", get(providers))
        .route("/api/runtime/settings", get(settings).post(save_settings))
        .route("/api/runtime/command", post(command))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StatusQuery {
    workdir: Option<String>,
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

async fn settings(State(state): State<AppState>) -> Result<Json<RuntimeSettingsResponse>, ApiError> {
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
