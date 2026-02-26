use std::path::PathBuf;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use tokio::fs;

use crate::application::{
    dto::runtime::RuntimeMemberScorePolicyItem, errors::ApplicationError,
    ports::outbound::RuntimePaths,
};

const MEMBER_SCORE_POLICY_FILE: &str = "member-score-policy.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedMemberScorePolicy {
    updated_at: String,
    policy: RuntimeMemberScorePolicyItem,
}

pub(super) fn policy_override_path(paths: &RuntimePaths) -> PathBuf {
    paths
        .company_dir
        .join("config")
        .join(MEMBER_SCORE_POLICY_FILE)
}

pub(super) async fn read_policy_override(
    paths: &RuntimePaths,
) -> Result<Option<RuntimeMemberScorePolicyItem>, ApplicationError> {
    let path = policy_override_path(paths);
    if !path.exists() {
        return Ok(None);
    }

    let raw = fs::read_to_string(&path).await?;
    let parsed = serde_json::from_str::<PersistedMemberScorePolicy>(&raw)
        .map_err(|err| ApplicationError::Serialization(err.to_string()))?;
    Ok(Some(parsed.policy))
}

pub(super) async fn write_policy_override(
    paths: &RuntimePaths,
    policy: &RuntimeMemberScorePolicyItem,
) -> Result<String, ApplicationError> {
    let path = policy_override_path(paths);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).await?;
    }
    let payload = PersistedMemberScorePolicy {
        updated_at: Utc::now().to_rfc3339(),
        policy: policy.clone(),
    };
    let encoded = serde_json::to_string_pretty(&payload)
        .map_err(|err| ApplicationError::Serialization(err.to_string()))?;
    fs::write(&path, encoded).await?;
    Ok(path.to_string_lossy().to_string())
}
