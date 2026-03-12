use std::{collections::VecDeque, time::Duration};

use axum::{
    Router,
    extract::{
        Query, State,
        ws::{Message, WebSocket, WebSocketUpgrade},
    },
    response::IntoResponse,
    routing::get,
};
use serde::Deserialize;
use tokio::time::{Instant, MissedTickBehavior};
use tracing::{debug, warn};

use crate::{
    application::{
        dto::{
            envelope::build_envelope,
            runtime::{RuntimeErrorPayload, RuntimeSnapshot, RuntimeSubscribeMessage},
        },
        errors::ApplicationError,
    },
    infrastructure::bootstrap::AppState,
};

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/ws/runtime", get(ws_runtime))
        .route("/ws/projects/{project_id}", get(ws_project))
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct WsConnectQuery {
    workdir: Option<String>,
}

async fn ws_runtime(
    ws: WebSocketUpgrade,
    Query(query): Query<WsConnectQuery>,
    State(state): State<AppState>,
) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_socket(socket, state, query.workdir))
}

async fn handle_socket(mut socket: WebSocket, state: AppState, query_workdir: Option<String>) {
    let mut push_rx = state.runtime_service.subscribe();
    let mut subscribed_workdir = None;
    let mut initial_snapshot: Option<RuntimeSnapshot> = None;

    if let Some(workdir) = sanitize_optional_workdir(query_workdir) {
        match state.runtime_service.status(workdir).await {
            Ok(snapshot) => {
                subscribed_workdir = snapshot.workdir.clone();
                initial_snapshot = Some(snapshot);
            }
            Err(error) => {
                let payload = build_runtime_error_payload(&error);
                if send_json(&mut socket, payload).await.is_err() {
                    return;
                }
            }
        }
    }

    if send_json(
        &mut socket,
        state
            .runtime_service
            .build_connected_message(subscribed_workdir.clone()),
    )
    .await
    .is_err()
    {
        return;
    }

    if let Some(snapshot) = initial_snapshot {
        let envelope = build_envelope("runtime:snapshot", snapshot);
        let Ok(value) = serde_json::to_value(envelope) else {
            return;
        };

        if send_json(&mut socket, value).await.is_err() {
            return;
        }
    }

    let mut heartbeat = tokio::time::interval(Duration::from_millis(
        state.ws_heartbeat_interval_ms.max(1_000),
    ));
    heartbeat.set_missed_tick_behavior(MissedTickBehavior::Delay);

    let mut last_activity = Instant::now();
    let idle_timeout = Duration::from_millis(state.ws_idle_timeout_ms.max(5_000));
    let mut seen_request_ids: VecDeque<String> = VecDeque::new();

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
                let Some(result) = incoming else {
                    break;
                };

                match result {
                    Ok(Message::Text(text)) => {
                        last_activity = Instant::now();
                        let text = text.to_string();
                        handle_client_text(
                            &mut socket,
                            &state,
                            text,
                            &mut subscribed_workdir,
                            &mut seen_request_ids,
                        ).await;
                    }
                    Ok(Message::Ping(payload)) => {
                        last_activity = Instant::now();
                        if socket.send(Message::Pong(payload)).await.is_err() {
                            break;
                        }
                    }
                    Ok(Message::Pong(_)) => {
                        last_activity = Instant::now();
                    }
                    Ok(Message::Close(_)) => {
                        break;
                    }
                    Ok(Message::Binary(_)) => {
                        debug!("ignore binary websocket message");
                    }
                    Err(error) => {
                        warn!("websocket receive error: {}", error);
                        break;
                    }
                }
            }
            pushed = push_rx.recv() => {
                match pushed {
                    Ok(event) => {
                        if !should_forward(&subscribed_workdir, event.workdir.as_deref()) {
                            continue;
                        }

                        if send_json(&mut socket, event.payload).await.is_err() {
                            break;
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                        warn!("websocket push lagged; skipped {} messages", skipped);
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                        break;
                    }
                }
            }
        }
    }
}

async fn handle_client_text(
    socket: &mut WebSocket,
    state: &AppState,
    raw: String,
    subscribed_workdir: &mut Option<String>,
    seen_request_ids: &mut VecDeque<String>,
) {
    let parsed = match serde_json::from_str::<RuntimeSubscribeMessage>(&raw) {
        Ok(value) => value,
        Err(error) => {
            let payload = build_runtime_error_payload(&ApplicationError::Validation(format!(
                "메시지 파싱 실패: {}",
                error
            )));
            let _ = send_json(socket, payload).await;
            return;
        }
    };

    if parsed.message_type != "runtime:subscribe" {
        return;
    }

    if let Some(request_id) = parsed.request_id.clone() {
        if seen_request_ids.iter().any(|id| id == &request_id) {
            return;
        }

        seen_request_ids.push_back(request_id);
        while seen_request_ids.len() > 128 {
            seen_request_ids.pop_front();
        }
    }

    let requested_workdir = parsed
        .payload
        .and_then(|payload| payload.workdir)
        .or(parsed.workdir)
        .and_then(|value| {
            let trimmed = value.trim().to_string();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            }
        });

    let mut next_workdir = None;
    let mut snapshot_value = None;

    if let Some(workdir) = requested_workdir {
        match state.runtime_service.status(workdir).await {
            Ok(snapshot) => {
                next_workdir = snapshot.workdir.clone();
                let envelope = build_envelope("runtime:snapshot", snapshot);
                snapshot_value = serde_json::to_value(envelope).ok();
            }
            Err(error) => {
                let payload = build_runtime_error_payload(&error);
                let _ = send_json(socket, payload).await;
                return;
            }
        }
    }

    *subscribed_workdir = next_workdir.clone();

    if send_json(
        socket,
        state
            .runtime_service
            .build_subscribed_message(next_workdir.clone()),
    )
    .await
    .is_err()
    {
        return;
    }

    if let Some(snapshot) = snapshot_value {
        let _ = send_json(socket, snapshot).await;
    }
}

fn sanitize_optional_workdir(workdir: Option<String>) -> Option<String> {
    workdir.and_then(|value| {
        let trimmed = value.trim().to_string();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed)
        }
    })
}

fn should_forward(subscribed_workdir: &Option<String>, event_workdir: Option<&str>) -> bool {
    let Some(target) = subscribed_workdir.as_ref() else {
        return false;
    };

    let Some(event_workdir) = event_workdir else {
        return false;
    };

    target == event_workdir
}

fn build_runtime_error_payload(error: &ApplicationError) -> serde_json::Value {
    let payload = RuntimeErrorPayload {
        error_code: error.error_code().to_string(),
        message: error.to_string(),
        request_id: format!("req-{}", uuid::Uuid::new_v4()),
    };

    serde_json::to_value(build_envelope("runtime:error", payload))
        .unwrap_or_else(|_| serde_json::json!({}))
}

async fn send_json(
    socket: &mut WebSocket,
    payload: serde_json::Value,
) -> Result<(), ApplicationError> {
    let text = serde_json::to_string(&payload)?;
    socket
        .send(Message::Text(text.into()))
        .await
        .map_err(|error| ApplicationError::Runtime(error.to_string()))
}

// ---------------------------------------------------------------------------
// Project WebSocket — /ws/projects/:projectId
// ---------------------------------------------------------------------------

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
    // Subscribe to project-level events
    let mut project_rx = state.project_service.ws_sender().subscribe();

    // Send connected message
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
                        // Future: handle client commands (e.g., submit task via WS)
                    }
                    _ => {}
                }
            }
            pushed = project_rx.recv() => {
                match pushed {
                    Ok(msg) => {
                        // Filter: only forward events for this project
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
