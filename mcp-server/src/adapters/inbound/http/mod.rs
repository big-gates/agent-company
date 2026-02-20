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
        dto::runtime::{RuntimeSnapshot, WorkdirRequest},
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
    let workdir = extract_required_workdir(request)?;
    let snapshot = state.runtime_service.init(workdir).await?;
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

fn extract_required_workdir(request: WorkdirRequest) -> Result<String, ApiError> {
    let Some(workdir) = request.workdir else {
        return Err(ApplicationError::Validation("workdir를 지정해 주세요.".to_string()).into());
    };

    if workdir.trim().is_empty() {
        return Err(ApplicationError::Validation("workdir를 지정해 주세요.".to_string()).into());
    }

    Ok(workdir)
}
