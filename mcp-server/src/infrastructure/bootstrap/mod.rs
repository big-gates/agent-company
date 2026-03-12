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
    adapters::{
        inbound::{http, websocket},
        outbound::{
            llm::OpenAiLlmAdapter,
            persistence::{LocalRuntimeRepositoryConfig, build_runtime_repository},
        },
    },
    application::{
        ports::outbound::{LlmPort, RuntimeRepository},
        usecases::runtime_control::{RuntimeConfig, RuntimeControlService},
    },
    infrastructure::{
        config::AppConfig,
        project_service::ProjectService,
    },
};

#[derive(Clone)]
pub struct AppState {
    pub runtime_service: Arc<RuntimeControlService>,
    pub project_service: Arc<ProjectService>,
    pub ws_heartbeat_interval_ms: u64,
    pub ws_idle_timeout_ms: u64,
    pub web_dist_dir: Option<PathBuf>,
}

pub struct BootstrapResult {
    pub app: Router,
    pub state: AppState,
}

struct RuntimePorts {
    repository: Arc<dyn RuntimeRepository>,
    llm: Arc<dyn LlmPort>,
}

fn build_runtime_ports(config: &AppConfig) -> RuntimePorts {
    let repository = build_runtime_repository(LocalRuntimeRepositoryConfig {
        events_max_entries: config.events_max_entries,
    });
    let llm: Arc<dyn LlmPort> = Arc::new(OpenAiLlmAdapter::from_env());

    RuntimePorts { repository, llm }
}

fn build_runtime_config(config: &AppConfig) -> RuntimeConfig {
    let runtime_defaults = RuntimeConfig::default();

    RuntimeConfig {
        loop_interval_ms: config.loop_interval_ms,
        events_tail_limit: config.events_tail_limit,
        metrics_max_entries: config.metrics_max_entries,
        rag_engine_root: config.rag_engine_root.clone(),
        rag_reindex_on_init: config.rag_reindex_on_init,
        project_context_refresh_interval_sec: runtime_defaults.project_context_refresh_interval_sec,
        work_multi_target_files_threshold: runtime_defaults.work_multi_target_files_threshold,
        work_multi_domain_threshold: runtime_defaults.work_multi_domain_threshold,
        work_multi_required_roles_threshold: runtime_defaults.work_multi_required_roles_threshold,
        work_multi_low_risk_member_limit: runtime_defaults.work_multi_low_risk_member_limit,
        work_multi_high_risk_member_limit: runtime_defaults.work_multi_high_risk_member_limit,
        work_member_score_base_implementation_bonus: runtime_defaults
            .work_member_score_base_implementation_bonus,
        work_member_score_backend_match_bonus: runtime_defaults
            .work_member_score_backend_match_bonus,
        work_member_score_backend_fallback_bonus: runtime_defaults
            .work_member_score_backend_fallback_bonus,
        work_member_score_rag_match_bonus: runtime_defaults.work_member_score_rag_match_bonus,
        work_member_score_rag_fallback_bonus: runtime_defaults.work_member_score_rag_fallback_bonus,
        work_member_score_frontend_match_bonus: runtime_defaults
            .work_member_score_frontend_match_bonus,
        work_member_score_frontend_fallback_bonus: runtime_defaults
            .work_member_score_frontend_fallback_bonus,
        work_member_score_quality_match_bonus: runtime_defaults
            .work_member_score_quality_match_bonus,
        work_member_score_quality_fallback_bonus: runtime_defaults
            .work_member_score_quality_fallback_bonus,
        work_member_score_high_risk_bonus: runtime_defaults.work_member_score_high_risk_bonus,
        work_target_file_hit_ratio_threshold: runtime_defaults.work_target_file_hit_ratio_threshold,
    }
}

fn dirs_or_home() -> PathBuf {
    std::env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp"))
}

pub fn build_app(config: &AppConfig) -> BootstrapResult {
    let runtime_ports = build_runtime_ports(config);
    let runtime_service = Arc::new(RuntimeControlService::new(
        runtime_ports.repository,
        runtime_ports.llm,
        build_runtime_config(config),
    ));

    let base_dir = dirs_or_home().join(".agentCompany");
    // Ensure base directory exists
    let _ = std::fs::create_dir_all(&base_dir);
    let project_service = Arc::new(ProjectService::new(base_dir));

    let state = AppState {
        runtime_service,
        project_service,
        ws_heartbeat_interval_ms: config.ws_heartbeat_interval_ms,
        ws_idle_timeout_ms: config.ws_idle_timeout_ms,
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
        .merge(http::router())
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
