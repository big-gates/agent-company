use std::{
    path::{Component, Path, PathBuf},
    sync::Arc,
};

use axum::{
    Router,
    extract::State,
    http::{Method, StatusCode, Uri, header},
    response::IntoResponse,
};
use tokio::fs;
use tower_http::cors::{Any, CorsLayer};

use crate::{
    adapters::inbound::{http, websocket},
    adapters::outbound::tools,
    application::ports::tool_provider_registry::ToolProviderRegistry,
    infrastructure::{config::AppConfig, project_service::ProjectService},
};

#[derive(Clone)]
pub struct AppState {
    pub project_service: Arc<ProjectService>,
    pub tool_registry: Arc<ToolProviderRegistry>,
    pub web_dist_dir: Option<PathBuf>,
}

pub struct BootstrapResult {
    pub app: Router,
    pub state: AppState,
}

fn dirs_or_home() -> PathBuf {
    std::env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp"))
}

pub fn build_app(config: &AppConfig) -> BootstrapResult {
    let base_dir = dirs_or_home().join(".agentCompany");
    let _ = std::fs::create_dir_all(&base_dir);
    let tool_registry = Arc::new(tools::register_default_providers());
    let project_service = Arc::new(ProjectService::new(base_dir, Arc::clone(&tool_registry)));

    let state = AppState {
        project_service,
        tool_registry,
        web_dist_dir: config.web_dist_dir.clone(),
    };

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PUT,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers(Any);

    let app = Router::new()
        .merge(http::v1::router())
        .merge(websocket::router())
        .fallback(serve_web_dist)
        .with_state(state.clone())
        .layer(cors);

    BootstrapResult { app, state }
}

async fn serve_web_dist(State(state): State<AppState>, uri: Uri) -> impl IntoResponse {
    let Some(web_dist_dir) = state.web_dist_dir.as_ref() else {
        return StatusCode::NOT_FOUND.into_response();
    };

    let path = uri.path();
    if path.starts_with("/api") || path.starts_with("/ws") {
        return StatusCode::NOT_FOUND.into_response();
    }

    let requested = path.trim_start_matches('/');
    let mut target_path = resolve_requested_web_path(web_dist_dir, requested)
        .unwrap_or_else(|| web_dist_dir.join("index.html"));

    if !target_path.is_file() {
        target_path = web_dist_dir.join("index.html");
    }

    match fs::read(&target_path).await {
        Ok(bytes) => {
            let content_type = content_type_for(&target_path);
            ([(header::CONTENT_TYPE, content_type)], bytes).into_response()
        }
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}

fn resolve_requested_web_path(web_dist_dir: &Path, requested: &str) -> Option<PathBuf> {
    if requested.is_empty() {
        return Some(web_dist_dir.join("index.html"));
    }

    let relative = Path::new(requested);
    if relative.components().any(|component| {
        matches!(
            component,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        )
    }) {
        return None;
    }

    Some(web_dist_dir.join(relative))
}

fn content_type_for(path: &Path) -> &'static str {
    match path
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
    {
        "html" => "text/html; charset=utf-8",
        "js" => "application/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json; charset=utf-8",
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "woff2" => "font/woff2",
        "woff" => "font/woff",
        "ttf" => "font/ttf",
        _ => "application/octet-stream",
    }
}
