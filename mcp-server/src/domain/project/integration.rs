use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

// ---------------------------------------------------------------------------
// IntegrationKind — registry of known integration types
// ---------------------------------------------------------------------------

/// All supported integration kinds. New integrations are added here.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntegrationKind {
    Github,
    Gitlab,
    Slack,
    Jira,
    Linear,
    Discord,
    Custom(String),
}

impl IntegrationKind {
    pub fn as_str(&self) -> &str {
        match self {
            Self::Github => "github",
            Self::Gitlab => "gitlab",
            Self::Slack => "slack",
            Self::Jira => "jira",
            Self::Linear => "linear",
            Self::Discord => "discord",
            Self::Custom(s) => s.as_str(),
        }
    }
}

impl std::fmt::Display for IntegrationKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

// ---------------------------------------------------------------------------
// IntegrationStatus
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntegrationStatus {
    /// Installed but not yet configured (no config / incomplete config).
    Installed,
    /// Installed and configured — actively running.
    Active,
    /// Temporarily disabled by user.
    Paused,
    /// Configuration error or connectivity issue.
    Error,
}

impl Default for IntegrationStatus {
    fn default() -> Self {
        Self::Installed
    }
}

// ---------------------------------------------------------------------------
// Integration
// ---------------------------------------------------------------------------

/// A pluggable integration installed on a project.
///
/// Storage: `{base_dir}/projects/{project_id}/integrations/{id}.json`
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Integration {
    pub id: String,
    pub project_id: String,
    pub kind: IntegrationKind,
    pub display_name: String,
    pub status: IntegrationStatus,
    /// Free-form JSON config. Structure depends on `kind`.
    /// e.g. for GitHub: { "repo": "owner/repo", "token": "...", "poll_interval_sec": 300, "label_routing": {} }
    #[serde(default)]
    pub config: Value,
    /// Human-readable error if status == Error.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_message: Option<String>,
    pub installed_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

// ---------------------------------------------------------------------------
// Integration catalog — describes available integrations to the frontend
// ---------------------------------------------------------------------------

/// Describes a single integration that can be installed.
#[derive(Clone, Debug, Serialize)]
pub struct IntegrationCatalogEntry {
    pub kind: IntegrationKind,
    pub display_name: String,
    pub description: String,
    pub icon: String,
    /// JSON Schema describing the expected `config` shape (as serde_json::Value).
    pub config_schema: Value,
}

/// Returns the built-in catalog of available integrations.
pub fn integration_catalog() -> Vec<IntegrationCatalogEntry> {
    vec![
        IntegrationCatalogEntry {
            kind: IntegrationKind::Github,
            display_name: "GitHub".into(),
            description: "Sync GitHub issues → tasks. Auto-comment on issues when tasks complete."
                .into(),
            icon: "github".into(),
            config_schema: serde_json::json!({
                "type": "object",
                "required": ["repo", "token"],
                "properties": {
                    "repo": {
                        "type": "string",
                        "title": "Repository",
                        "description": "owner/repo format",
                        "placeholder": "myorg/myrepo"
                    },
                    "token": {
                        "type": "string",
                        "title": "Access Token",
                        "description": "GitHub personal access token or fine-grained token",
                        "format": "password"
                    },
                    "poll_interval_sec": {
                        "type": "integer",
                        "title": "Poll Interval (sec)",
                        "default": 300,
                        "minimum": 60
                    },
                    "label_routing": {
                        "type": "object",
                        "title": "Label → Department Routing",
                        "description": "Maps GitHub label names to department IDs",
                        "additionalProperties": { "type": "string" }
                    }
                }
            }),
        },
        IntegrationCatalogEntry {
            kind: IntegrationKind::Gitlab,
            display_name: "GitLab".into(),
            description: "Receive GitLab webhook events and create tasks from issues/MRs.".into(),
            icon: "gitlab".into(),
            config_schema: serde_json::json!({
                "type": "object",
                "required": ["project_url", "token"],
                "properties": {
                    "project_url": {
                        "type": "string",
                        "title": "Project URL"
                    },
                    "token": {
                        "type": "string",
                        "title": "Access Token",
                        "format": "password"
                    }
                }
            }),
        },
        IntegrationCatalogEntry {
            kind: IntegrationKind::Slack,
            display_name: "Slack".into(),
            description:
                "Post task updates to Slack channels. Receive commands via Slash commands.".into(),
            icon: "slack".into(),
            config_schema: serde_json::json!({
                "type": "object",
                "required": ["webhook_url"],
                "properties": {
                    "webhook_url": {
                        "type": "string",
                        "title": "Webhook URL",
                        "description": "Slack incoming webhook URL"
                    },
                    "channel": {
                        "type": "string",
                        "title": "Channel",
                        "description": "Default channel for notifications"
                    },
                    "notify_on": {
                        "type": "array",
                        "title": "Notify On",
                        "items": { "type": "string", "enum": ["task_completed", "task_failed", "proposal_created"] },
                        "default": ["task_completed", "task_failed"]
                    }
                }
            }),
        },
        IntegrationCatalogEntry {
            kind: IntegrationKind::Jira,
            display_name: "Jira".into(),
            description: "Sync Jira issues ↔ tasks. Update issue status when tasks complete."
                .into(),
            icon: "jira".into(),
            config_schema: serde_json::json!({
                "type": "object",
                "required": ["base_url", "email", "api_token", "project_key"],
                "properties": {
                    "base_url": { "type": "string", "title": "Jira Base URL" },
                    "email": { "type": "string", "title": "Email" },
                    "api_token": { "type": "string", "title": "API Token", "format": "password" },
                    "project_key": { "type": "string", "title": "Project Key" }
                }
            }),
        },
        IntegrationCatalogEntry {
            kind: IntegrationKind::Linear,
            display_name: "Linear".into(),
            description: "Sync Linear issues → tasks with automatic status updates.".into(),
            icon: "linear".into(),
            config_schema: serde_json::json!({
                "type": "object",
                "required": ["api_key", "team_id"],
                "properties": {
                    "api_key": { "type": "string", "title": "API Key", "format": "password" },
                    "team_id": { "type": "string", "title": "Team ID" }
                }
            }),
        },
        IntegrationCatalogEntry {
            kind: IntegrationKind::Discord,
            display_name: "Discord".into(),
            description: "Post task updates to Discord channels via webhooks.".into(),
            icon: "discord".into(),
            config_schema: serde_json::json!({
                "type": "object",
                "required": ["webhook_url"],
                "properties": {
                    "webhook_url": { "type": "string", "title": "Webhook URL" }
                }
            }),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_has_entries() {
        let catalog = integration_catalog();
        assert!(catalog.len() >= 5);
        assert!(catalog.iter().any(|e| e.kind == IntegrationKind::Github));
    }

    #[test]
    fn kind_display() {
        assert_eq!(IntegrationKind::Github.as_str(), "github");
        assert_eq!(IntegrationKind::Custom("foo".into()).as_str(), "foo");
    }

    #[test]
    fn integration_roundtrip() {
        let i = Integration {
            id: "int-1".into(),
            project_id: "proj-1".into(),
            kind: IntegrationKind::Github,
            display_name: "GitHub".into(),
            status: IntegrationStatus::Active,
            config: serde_json::json!({"repo": "org/repo"}),
            error_message: None,
            installed_at: Utc::now(),
            updated_at: Utc::now(),
        };
        let json = serde_json::to_string(&i).unwrap();
        let parsed: Integration = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.kind, IntegrationKind::Github);
        assert_eq!(parsed.status, IntegrationStatus::Active);
    }
}
