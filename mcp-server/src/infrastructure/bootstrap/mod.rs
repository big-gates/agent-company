use std::sync::Arc;

use axum::{Router, http::Method};
use tower_http::cors::{Any, CorsLayer};

use crate::{
    adapters::{
        inbound::{http, websocket},
        outbound::{
            llm::OpenAiLlmAdapter,
            persistence::{LocalRuntimeRepository, LocalRuntimeRepositoryConfig},
        },
    },
    application::usecases::runtime_control::{RuntimeConfig, RuntimeControlService},
    infrastructure::config::AppConfig,
};

#[derive(Clone)]
pub struct AppState {
    pub runtime_service: Arc<RuntimeControlService>,
    pub ws_heartbeat_interval_ms: u64,
    pub ws_idle_timeout_ms: u64,
}

pub struct BootstrapResult {
    pub app: Router,
    pub state: AppState,
}

pub fn build_app(config: &AppConfig) -> BootstrapResult {
    let repository = Arc::new(LocalRuntimeRepository::new(LocalRuntimeRepositoryConfig {
        guideline_candidates: config.guideline_candidates(),
        events_max_entries: config.events_max_entries,
    }));

    let llm = Arc::new(OpenAiLlmAdapter::from_env());

    let runtime_service = Arc::new(RuntimeControlService::new(
        repository,
        llm,
        RuntimeConfig {
            loop_interval_ms: config.loop_interval_ms,
            events_tail_limit: config.events_tail_limit,
            metrics_max_entries: config.metrics_max_entries,
        },
    ));

    let state = AppState {
        runtime_service,
        ws_heartbeat_interval_ms: config.ws_heartbeat_interval_ms,
        ws_idle_timeout_ms: config.ws_idle_timeout_ms,
    };

    let cors = CorsLayer::new()
        .allow_origin(Any)
        .allow_methods([
            Method::GET,
            Method::POST,
            Method::PATCH,
            Method::DELETE,
            Method::OPTIONS,
        ])
        .allow_headers(Any);

    let app = Router::new()
        .merge(http::router())
        .merge(websocket::router())
        .with_state(state.clone())
        .layer(cors);

    BootstrapResult { app, state }
}
