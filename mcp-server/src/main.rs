#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::await_holding_lock)]

mod adapters;
mod application;
mod domain;
mod infrastructure;

use std::sync::Arc;

use anyhow::Context;
use tokio::net::TcpListener;
use tracing::{error, info};

use crate::{
    application::usecases::runtime_control::RuntimeControlService,
    infrastructure::{bootstrap::build_app, config::AppConfig, observability::init_tracing},
};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    init_tracing();

    let config = AppConfig::from_env();
    let bind_address = config.bind_address();
    let bootstrap = build_app(&config);

    let listener = TcpListener::bind(&bind_address)
        .await
        .with_context(|| format!("서버 바인딩 실패: {bind_address}"))?;

    info!("[agent-company-api] listening on http://{}", bind_address);
    info!("[agent-company-api] websocket on ws://{}/ws/runtime", bind_address);

    let runtime_service = bootstrap.state.runtime_service.clone();

    axum::serve(listener, bootstrap.app)
        .with_graceful_shutdown(shutdown_signal(runtime_service))
        .await
        .context("HTTP 서버 실행 실패")?;

    Ok(())
}

async fn shutdown_signal(runtime_service: Arc<RuntimeControlService>) {
    tokio::select! {
        _ = async {
            let _ = tokio::signal::ctrl_c().await;
        } => {}
        _ = wait_sigterm() => {}
    }

    info!("종료 신호 수신");
    if let Err(error) = runtime_service.stop(None).await {
        error!("runtime stop during shutdown failed: {}", error);
    }
}

#[cfg(unix)]
async fn wait_sigterm() {
    use tokio::signal::unix::{SignalKind, signal};

    if let Ok(mut stream) = signal(SignalKind::terminate()) {
        let _ = stream.recv().await;
    }
}

#[cfg(not(unix))]
async fn wait_sigterm() {
    std::future::pending::<()>().await;
}
