use chrono::Utc;
use serde::Serialize;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WsEnvelope<T: Serialize> {
    #[serde(rename = "type")]
    pub message_type: String,
    pub version: String,
    pub request_id: String,
    pub timestamp: String,
    pub payload: T,
}

pub fn build_envelope<T: Serialize>(message_type: impl Into<String>, payload: T) -> WsEnvelope<T> {
    WsEnvelope {
        message_type: message_type.into(),
        version: "1.0".to_string(),
        request_id: format!("req-{}", Uuid::new_v4()),
        timestamp: Utc::now().to_rfc3339(),
        payload,
    }
}
