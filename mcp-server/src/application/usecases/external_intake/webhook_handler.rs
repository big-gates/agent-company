//! Webhook payload validation and normalization.

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Deserialize)]
pub struct WebhookPayload {
    pub source: String,
    pub event_type: String,
    pub payload: Value,
}

#[derive(Debug, Clone, Serialize)]
pub struct NormalizedEvent {
    pub source: String,
    pub event_type: String,
    pub title: String,
    pub description: String,
    pub priority: String,
    pub suggested_category: Option<String>,
    pub metadata: Value,
}

/// Normalize a webhook payload into a standard event format.
pub fn normalize_payload(webhook: &WebhookPayload) -> NormalizedEvent {
    match webhook.source.as_str() {
        "github" => normalize_github(webhook),
        "gitlab" => normalize_gitlab(webhook),
        _ => normalize_generic(webhook),
    }
}

fn normalize_github(webhook: &WebhookPayload) -> NormalizedEvent {
    let payload = &webhook.payload;
    let event_type = webhook.event_type.as_str();

    match event_type {
        "issues.opened" | "issues" => {
            let title = payload
                .get("issue")
                .and_then(|i| i.get("title"))
                .and_then(|t| t.as_str())
                .unwrap_or("New issue")
                .to_string();
            let body = payload
                .get("issue")
                .and_then(|i| i.get("body"))
                .and_then(|b| b.as_str())
                .unwrap_or("")
                .to_string();
            let labels: Vec<String> = payload
                .get("issue")
                .and_then(|i| i.get("labels"))
                .and_then(|l| l.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.get("name").and_then(|n| n.as_str()))
                        .map(|s| s.to_string())
                        .collect()
                })
                .unwrap_or_default();
            let priority = if labels
                .iter()
                .any(|l| l.contains("critical") || l.contains("urgent"))
            {
                "high"
            } else {
                "normal"
            };
            NormalizedEvent {
                source: "github".into(),
                event_type: "issue_opened".into(),
                title: format!("GitHub Issue: {}", title),
                description: body,
                priority: priority.into(),
                suggested_category: Some("bug".into()),
                metadata: payload.clone(),
            }
        }
        "check_suite.completed" | "check_suite" => {
            let conclusion = payload
                .get("check_suite")
                .and_then(|cs| cs.get("conclusion"))
                .and_then(|c| c.as_str())
                .unwrap_or("unknown");
            if conclusion == "failure" {
                NormalizedEvent {
                    source: "github".into(),
                    event_type: "ci_failed".into(),
                    title: "CI check suite failed".into(),
                    description: format!("Check suite concluded with: {}", conclusion),
                    priority: "high".into(),
                    suggested_category: Some("bug".into()),
                    metadata: payload.clone(),
                }
            } else {
                NormalizedEvent {
                    source: "github".into(),
                    event_type: "ci_passed".into(),
                    title: format!("CI check suite: {}", conclusion),
                    description: String::new(),
                    priority: "low".into(),
                    suggested_category: None,
                    metadata: payload.clone(),
                }
            }
        }
        "pull_request.review_requested" | "pull_request" => {
            let pr_title = payload
                .get("pull_request")
                .and_then(|pr| pr.get("title"))
                .and_then(|t| t.as_str())
                .unwrap_or("PR review")
                .to_string();
            NormalizedEvent {
                source: "github".into(),
                event_type: "review_requested".into(),
                title: format!("Review: {}", pr_title),
                description: "Code review requested for PR".into(),
                priority: "normal".into(),
                suggested_category: Some("review".into()),
                metadata: payload.clone(),
            }
        }
        _ => normalize_generic(webhook),
    }
}

fn normalize_gitlab(webhook: &WebhookPayload) -> NormalizedEvent {
    let payload = &webhook.payload;
    let title = payload
        .get("object_attributes")
        .and_then(|oa| oa.get("title"))
        .and_then(|t| t.as_str())
        .unwrap_or("GitLab event")
        .to_string();
    NormalizedEvent {
        source: "gitlab".into(),
        event_type: webhook.event_type.clone(),
        title,
        description: payload
            .get("object_attributes")
            .and_then(|oa| oa.get("description"))
            .and_then(|d| d.as_str())
            .unwrap_or("")
            .to_string(),
        priority: "normal".into(),
        suggested_category: None,
        metadata: payload.clone(),
    }
}

fn normalize_generic(webhook: &WebhookPayload) -> NormalizedEvent {
    NormalizedEvent {
        source: webhook.source.clone(),
        event_type: webhook.event_type.clone(),
        title: format!("{}: {}", webhook.source, webhook.event_type),
        description: serde_json::to_string_pretty(&webhook.payload).unwrap_or_default(),
        priority: "normal".into(),
        suggested_category: None,
        metadata: webhook.payload.clone(),
    }
}
