use std::time::Duration;

use axum::{
    Router,
    extract::{
        State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    response::IntoResponse,
    routing::get,
};
use tokio::time::{Instant, MissedTickBehavior};
use tracing::warn;

use crate::infrastructure::bootstrap::AppState;

pub fn router() -> Router<AppState> {
    Router::new().route("/ws/projects/{project_id}", get(ws_project))
}

async fn ws_project(
    ws: WebSocketUpgrade,
    axum::extract::Path(project_id): axum::extract::Path<String>,
    State(state): State<AppState>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_project_socket(socket, state, project_id))
}

async fn handle_project_socket(
    mut socket: WebSocket,
    state: AppState,
    project_id: String,
) {
    let mut project_rx = state.project_service.ws_sender().subscribe();

    let connected = serde_json::json!({
        "type": "project:connected",
        "projectId": project_id,
    });
    if send_json(&mut socket, connected).await.is_err() {
        return;
    }

    let mut heartbeat = tokio::time::interval(Duration::from_secs(15));
    heartbeat.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let mut last_activity = Instant::now();
    let idle_timeout = Duration::from_secs(300);

    loop {
        tokio::select! {
            _ = heartbeat.tick() => {
                if last_activity.elapsed() > idle_timeout {
                    let _ = socket.send(Message::Close(None)).await;
                    break;
                }
                if socket.send(Message::Ping(Vec::new().into())).await.is_err() {
                    break;
                }
            }
            incoming = socket.recv() => {
                let Some(result) = incoming else { break; };
                match result {
                    Ok(Message::Ping(payload)) => {
                        last_activity = Instant::now();
                        if socket.send(Message::Pong(payload)).await.is_err() {
                            break;
                        }
                    }
                    Ok(Message::Pong(_)) => {
                        last_activity = Instant::now();
                    }
                    Ok(Message::Close(_)) => break,
                    Ok(Message::Text(_)) => {
                        last_activity = Instant::now();
                    }
                    _ => {}
                }
            }
            pushed = project_rx.recv() => {
                match pushed {
                    Ok(msg) => {
                        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&msg) {
                            let event_project_id = val.get("projectId")
                                .and_then(|v| v.as_str())
                                .unwrap_or("");
                            if event_project_id == project_id {
                                if send_json(&mut socket, val).await.is_err() {
                                    break;
                                }
                            }
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                        warn!("project ws lagged; skipped {} messages", skipped);
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
        }
    }
}

async fn send_json(
    socket: &mut WebSocket,
    payload: serde_json::Value,
) -> Result<(), String> {
    let text = serde_json::to_string(&payload).map_err(|e| e.to_string())?;
    socket
        .send(Message::Text(text.into()))
        .await
        .map_err(|e| e.to_string())
}
