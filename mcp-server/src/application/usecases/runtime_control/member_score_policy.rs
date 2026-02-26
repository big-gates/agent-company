use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    path::PathBuf,
};

use chrono::{Duration, Utc};
use serde::{Deserialize, Serialize};
use tokio::{fs, io::AsyncWriteExt};

use crate::application::{
    dto::runtime::RuntimeMemberScorePolicyItem, errors::ApplicationError,
    ports::outbound::RuntimePaths,
};

const MEMBER_SCORE_POLICY_FILE: &str = "member-score-policy.json";
const MEMBER_SCORE_POLICY_APPROVAL_FILE: &str = "member-score-policy-approval.json";
const MEMBER_SCORE_POLICY_HISTORY_FILE: &str = "member-score-policy-history.ndjson";
pub(super) const MEMBER_SCORE_POLICY_APPROVAL_TTL_SECONDS: i64 = 30 * 60;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PersistedMemberScorePolicy {
    updated_at: String,
    policy: RuntimeMemberScorePolicyItem,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct PendingPolicyApproval {
    pub approval_id: String,
    pub created_at: String,
    pub expires_at: String,
    pub policy_hash: String,
    pub policy: RuntimeMemberScorePolicyItem,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct PolicyHistoryEntry {
    pub entry_id: String,
    pub timestamp: String,
    pub action: String,
    pub request_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_policy: Option<RuntimeMemberScorePolicyItem>,
    pub applied_policy: RuntimeMemberScorePolicyItem,
    pub recommendation_distance_before: i32,
    pub recommendation_distance_after: i32,
}

fn config_dir(paths: &RuntimePaths) -> PathBuf {
    paths.company_dir.join("config")
}

pub(super) fn policy_override_path(paths: &RuntimePaths) -> PathBuf {
    config_dir(paths).join(MEMBER_SCORE_POLICY_FILE)
}

pub(super) fn pending_approval_path(paths: &RuntimePaths) -> PathBuf {
    config_dir(paths).join(MEMBER_SCORE_POLICY_APPROVAL_FILE)
}

pub(super) fn policy_history_path(paths: &RuntimePaths) -> PathBuf {
    config_dir(paths).join(MEMBER_SCORE_POLICY_HISTORY_FILE)
}

pub(super) fn policy_fingerprint(policy: &RuntimeMemberScorePolicyItem) -> String {
    let canonical = format!(
        "{}/{}/{}/{}/{}/{}/{}/{}/{}/{}",
        policy.base_implementation_profile_bonus,
        policy.backend_match_bonus,
        policy.backend_fallback_bonus,
        policy.rag_match_bonus,
        policy.rag_fallback_bonus,
        policy.frontend_match_bonus,
        policy.frontend_fallback_bonus,
        policy.quality_match_bonus,
        policy.quality_fallback_bonus,
        policy.high_risk_bonus
    );
    let mut hasher = DefaultHasher::new();
    canonical.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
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
    fs::write(&path, format!("{encoded}\n")).await?;
    Ok(path.to_string_lossy().to_string())
}

pub(super) fn default_approval_expiry() -> String {
    (Utc::now() + Duration::seconds(MEMBER_SCORE_POLICY_APPROVAL_TTL_SECONDS)).to_rfc3339()
}

pub(super) async fn read_pending_approval(
    paths: &RuntimePaths,
) -> Result<Option<PendingPolicyApproval>, ApplicationError> {
    let path = pending_approval_path(paths);
    if !path.exists() {
        return Ok(None);
    }
    let raw = fs::read_to_string(&path).await?;
    let parsed = serde_json::from_str::<PendingPolicyApproval>(&raw)
        .map_err(|err| ApplicationError::Serialization(err.to_string()))?;
    Ok(Some(parsed))
}

pub(super) async fn write_pending_approval(
    paths: &RuntimePaths,
    approval: &PendingPolicyApproval,
) -> Result<String, ApplicationError> {
    let path = pending_approval_path(paths);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).await?;
    }
    let encoded = serde_json::to_string_pretty(approval)
        .map_err(|err| ApplicationError::Serialization(err.to_string()))?;
    fs::write(&path, format!("{encoded}\n")).await?;
    Ok(path.to_string_lossy().to_string())
}

pub(super) async fn clear_pending_approval(paths: &RuntimePaths) {
    let path = pending_approval_path(paths);
    if path.exists() {
        let _ = fs::remove_file(path).await;
    }
}

pub(super) async fn append_policy_history(
    paths: &RuntimePaths,
    entry: &PolicyHistoryEntry,
) -> Result<String, ApplicationError> {
    let path = policy_history_path(paths);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).await?;
    }
    let encoded = serde_json::to_string(entry)
        .map_err(|err| ApplicationError::Serialization(err.to_string()))?;
    let mut file = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .await?;
    file.write_all(encoded.as_bytes()).await?;
    file.write_all(b"\n").await?;
    file.flush().await?;
    Ok(path.to_string_lossy().to_string())
}

pub(super) async fn read_policy_history(
    paths: &RuntimePaths,
    limit: usize,
) -> Result<Vec<PolicyHistoryEntry>, ApplicationError> {
    let path = policy_history_path(paths);
    if !path.exists() {
        return Ok(Vec::new());
    }
    let raw = fs::read_to_string(&path).await?;
    let mut parsed = raw
        .lines()
        .filter_map(|line| {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                return None;
            }
            serde_json::from_str::<PolicyHistoryEntry>(trimmed).ok()
        })
        .collect::<Vec<_>>();
    if parsed.len() > limit {
        let start = parsed.len().saturating_sub(limit);
        parsed = parsed[start..].to_vec();
    }
    Ok(parsed)
}
