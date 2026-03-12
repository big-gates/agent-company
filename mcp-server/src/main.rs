#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::await_holding_lock
)]
#![allow(
    dead_code,
    clippy::collapsible_if,
    clippy::doc_lazy_continuation,
    clippy::enum_variant_names,
    clippy::for_kv_map,
    clippy::io_other_error,
    clippy::len_zero,
    clippy::let_and_return,
    clippy::manual_clamp,
    clippy::manual_is_multiple_of,
    clippy::manual_pattern_char_comparison,
    clippy::manual_range_contains,
    clippy::manual_strip,
    clippy::question_mark,
    clippy::too_many_arguments
)]
#![cfg_attr(test, allow(clippy::expect_used, clippy::panic, clippy::unwrap_used))]

mod adapters;
mod application;
mod domain;
mod infrastructure;

use std::{env, path::PathBuf, process::Stdio, sync::Arc, time::Duration};

use anyhow::Context;
use tokio::{
    net::TcpListener,
    process::{Child, Command},
    time::timeout,
};
use tracing::{error, info, warn};

use crate::{
    application::usecases::runtime_control::RuntimeControlService,
    infrastructure::{bootstrap::build_app, config::AppConfig, observability::init_tracing},
};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    init_tracing();

    let cli_args = parse_cli_args()?;
    if cli_args.help {
        print_help();
        return Ok(());
    }

    let config = AppConfig::from_env();
    let bind_address = config.bind_address();
    let bootstrap = build_app(&config);

    let mut web_child = if cli_args.with_web {
        Some(start_web_dev_server().await?)
    } else {
        None
    };

    let listener = TcpListener::bind(&bind_address)
        .await
        .with_context(|| format!("서버 바인딩 실패: {bind_address}"))?;

    info!("[agent-company-api] listening on http://{}", bind_address);
    info!(
        "[agent-company-api] websocket on ws://{}/ws/runtime",
        bind_address
    );
    if let Some(web_dist_dir) = config.web_dist_dir.as_ref() {
        info!(
            "[agent-company-api] web ui on http://{} (dist={})",
            bind_address,
            web_dist_dir.display()
        );
    }

    // Auto-migrate legacy data on startup
    let project_service = bootstrap.state.project_service.clone();
    match project_service.run_migration().await {
        Ok(Some(result)) => info!(
            "[agent-company-api] migration completed: {} projects, {} departments, {} agents",
            result.projects_created, result.departments_created, result.agents_migrated
        ),
        Ok(None) => {}
        Err(e) => warn!("[agent-company-api] migration failed (non-fatal): {e}"),
    }

    let runtime_service = bootstrap.state.runtime_service.clone();
    runtime_service.start_configured_runtimes().await;
    let serve_result = axum::serve(listener, bootstrap.app)
        .with_graceful_shutdown(shutdown_signal(runtime_service))
        .await
        .context("HTTP 서버 실행 실패");

    if let Some(child) = web_child.take() {
        shutdown_web_dev_server(child).await;
    }

    serve_result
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

#[derive(Debug, Clone, Copy, Default)]
struct CliArgs {
    with_web: bool,
    help: bool,
}

fn parse_cli_args() -> anyhow::Result<CliArgs> {
    let mut args = CliArgs::default();

    for token in env::args().skip(1) {
        match token.as_str() {
            "--with-web" => args.with_web = true,
            "--help" | "-h" => args.help = true,
            unknown => {
                anyhow::bail!(
                    "지원하지 않는 인자입니다: {unknown}. 사용 가능한 인자: --with-web, --help"
                )
            }
        }
    }

    Ok(args)
}

fn print_help() {
    println!("사용법: cargo run -- [--with-web]");
    println!("  --with-web   MCP 서버 시작과 함께 web(Vite dev server)도 함께 실행");
    println!("  --help       도움말 출력");
}

#[derive(Debug, Clone)]
struct WebDevConfig {
    web_dir: PathBuf,
    host: String,
    port: u16,
}

impl WebDevConfig {
    fn from_env() -> anyhow::Result<Self> {
        let cwd = env::current_dir().context("현재 디렉토리 확인 실패")?;

        let raw_dir =
            env::var("AGENT_COMPANY_WEB_DEV_DIR").unwrap_or_else(|_| "../web".to_string());
        let parsed_dir = PathBuf::from(raw_dir);
        let web_dir = if parsed_dir.is_absolute() {
            parsed_dir
        } else {
            cwd.join(parsed_dir)
        };

        let host =
            env::var("AGENT_COMPANY_WEB_DEV_HOST").unwrap_or_else(|_| "127.0.0.1".to_string());
        let port = env::var("AGENT_COMPANY_WEB_DEV_PORT")
            .ok()
            .and_then(|value| value.parse::<u16>().ok())
            .unwrap_or(5173);

        if !web_dir.exists() {
            anyhow::bail!(
                "web 디렉토리를 찾지 못했습니다: {} (AGENT_COMPANY_WEB_DEV_DIR 확인 필요)",
                web_dir.display()
            );
        }

        let package_json = web_dir.join("package.json");
        if !package_json.exists() {
            anyhow::bail!(
                "web package.json을 찾지 못했습니다: {}",
                package_json.display()
            );
        }

        Ok(Self {
            web_dir,
            host,
            port,
        })
    }
}

async fn start_web_dev_server() -> anyhow::Result<Child> {
    let config = WebDevConfig::from_env()?;
    let npm_bin = if cfg!(windows) { "npm.cmd" } else { "npm" };

    info!(
        "[agent-company-api] web dev server starting: dir={} url=http://{}:{}",
        config.web_dir.display(),
        config.host,
        config.port
    );

    let child = Command::new(npm_bin)
        .arg("run")
        .arg("dev")
        .arg("--")
        .arg("--host")
        .arg(&config.host)
        .arg("--port")
        .arg(config.port.to_string())
        .current_dir(&config.web_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::inherit())
        .stderr(Stdio::inherit())
        .spawn()
        .with_context(|| {
            format!(
                "web dev server 실행 실패: `{npm_bin} run dev -- --host {} --port {}`",
                config.host, config.port
            )
        })?;

    info!(
        "[agent-company-api] web dev server started: http://{}:{}",
        config.host, config.port
    );

    Ok(child)
}

async fn shutdown_web_dev_server(mut child: Child) {
    if let Some(pid) = child.id() {
        info!("[agent-company-api] web dev server stopping: pid={pid}");
    } else {
        info!("[agent-company-api] web dev server stopping");
    }

    if let Err(error) = child.start_kill() {
        warn!("web dev server kill signal failed: {}", error);
    }

    match timeout(Duration::from_secs(5), child.wait()).await {
        Ok(Ok(status)) => {
            info!("[agent-company-api] web dev server stopped: status={status}");
        }
        Ok(Err(error)) => {
            warn!("web dev server wait failed: {}", error);
        }
        Err(_) => {
            warn!("web dev server stop timeout exceeded");
        }
    }
}
