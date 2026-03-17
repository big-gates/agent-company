use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use reqwest::Client;
use serde::{Deserialize, Serialize};

use crate::domain::project::entities::GitHubConfig;

// ---------------------------------------------------------------------------
// GitHub API response types
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct GitHubIssue {
    pub number: u64,
    pub title: String,
    pub body: Option<String>,
    pub labels: Vec<GitHubLabel>,
    pub state: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Deserialize)]
pub struct GitHubLabel {
    pub name: String,
}

#[derive(Debug, Serialize)]
struct CommentBody {
    body: String,
}

#[derive(Debug, Serialize)]
struct LabelsBody {
    labels: Vec<String>,
}

// ---------------------------------------------------------------------------
// GitHubConnector
// ---------------------------------------------------------------------------

pub struct GitHubConnector {
    client: Client,
    config: GitHubConfig,
}

impl GitHubConnector {
    pub fn new(config: GitHubConfig) -> Self {
        Self {
            client: Client::new(),
            config,
        }
    }

    fn api_url(&self, path: &str) -> String {
        format!("https://api.github.com/repos/{}{}", self.config.repo, path)
    }

    /// Fetch all open issues from the configured repository.
    pub async fn fetch_open_issues(&self) -> Result<Vec<GitHubIssue>> {
        let url = self.api_url("/issues?state=open");
        let resp = self
            .client
            .get(&url)
            .header("User-Agent", "agentCompany-mcp-server")
            .header("Accept", "application/vnd.github+json")
            .bearer_auth(&self.config.token)
            .send()
            .await
            .context("Failed to send request to GitHub API")?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            anyhow::bail!("GitHub API returned {status}: {body}");
        }

        let issues: Vec<GitHubIssue> = resp
            .json()
            .await
            .context("Failed to parse GitHub issues response")?;
        Ok(issues)
    }

    /// Add a comment to a GitHub issue.
    pub async fn add_comment(&self, issue_number: u64, body: &str) -> Result<()> {
        let url = self.api_url(&format!("/issues/{issue_number}/comments"));
        let resp = self
            .client
            .post(&url)
            .header("User-Agent", "agentCompany-mcp-server")
            .header("Accept", "application/vnd.github+json")
            .bearer_auth(&self.config.token)
            .json(&CommentBody {
                body: body.to_string(),
            })
            .send()
            .await
            .context("Failed to post comment to GitHub")?;

        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            anyhow::bail!("GitHub API returned {status} when adding comment: {text}");
        }
        Ok(())
    }

    /// Replace all labels on a GitHub issue.
    pub async fn update_labels(&self, issue_number: u64, labels: &[String]) -> Result<()> {
        let url = self.api_url(&format!("/issues/{issue_number}/labels"));
        let resp = self
            .client
            .put(&url)
            .header("User-Agent", "agentCompany-mcp-server")
            .header("Accept", "application/vnd.github+json")
            .bearer_auth(&self.config.token)
            .json(&LabelsBody {
                labels: labels.to_vec(),
            })
            .send()
            .await
            .context("Failed to update labels on GitHub")?;

        if !resp.status().is_success() {
            let status = resp.status();
            let text = resp.text().await.unwrap_or_default();
            anyhow::bail!("GitHub API returned {status} when updating labels: {text}");
        }
        Ok(())
    }

    /// Match issue labels against label_routing config.
    /// Returns the first matching department_id.
    pub fn route_issue_to_department(&self, issue: &GitHubIssue) -> Option<String> {
        for label in &issue.labels {
            if let Some(dept_id) = self.config.label_routing.get(&label.name) {
                return Some(dept_id.clone());
            }
        }
        None
    }

    /// Convert a GitHub issue into task fields: (title, description, tags).
    pub fn issue_to_task_fields(&self, issue: &GitHubIssue) -> (String, String, Vec<String>) {
        let title = format!("GH-{}: {}", issue.number, issue.title);
        let description = issue.body.clone().unwrap_or_default();
        let tags: Vec<String> = issue.labels.iter().map(|l| l.name.clone()).collect();
        (title, description, tags)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn make_config() -> GitHubConfig {
        let mut label_routing = HashMap::new();
        label_routing.insert("backend".to_string(), "dept-backend".to_string());
        label_routing.insert("frontend".to_string(), "dept-frontend".to_string());
        GitHubConfig {
            repo: "owner/repo".to_string(),
            token: "test-token".to_string(),
            poll_interval_sec: 60,
            label_routing,
        }
    }

    fn make_issue(labels: &[&str]) -> GitHubIssue {
        GitHubIssue {
            number: 42,
            title: "Fix login bug".to_string(),
            body: Some("Users cannot log in".to_string()),
            labels: labels
                .iter()
                .map(|n| GitHubLabel {
                    name: n.to_string(),
                })
                .collect(),
            state: "open".to_string(),
            created_at: Utc::now(),
            updated_at: Utc::now(),
        }
    }

    #[test]
    fn route_issue_matches_first_label() {
        let connector = GitHubConnector::new(make_config());
        let issue = make_issue(&["bug", "backend"]);
        assert_eq!(
            connector.route_issue_to_department(&issue),
            Some("dept-backend".to_string())
        );
    }

    #[test]
    fn route_issue_returns_none_when_no_match() {
        let connector = GitHubConnector::new(make_config());
        let issue = make_issue(&["bug", "urgent"]);
        assert_eq!(connector.route_issue_to_department(&issue), None);
    }

    #[test]
    fn issue_to_task_fields_formats_correctly() {
        let connector = GitHubConnector::new(make_config());
        let issue = make_issue(&["backend", "bug"]);
        let (title, desc, tags) = connector.issue_to_task_fields(&issue);
        assert_eq!(title, "GH-42: Fix login bug");
        assert_eq!(desc, "Users cannot log in");
        assert_eq!(tags, vec!["backend".to_string(), "bug".to_string()]);
    }

    #[test]
    fn issue_to_task_fields_handles_empty_body() {
        let connector = GitHubConnector::new(make_config());
        let mut issue = make_issue(&[]);
        issue.body = None;
        let (_, desc, tags) = connector.issue_to_task_fields(&issue);
        assert_eq!(desc, "");
        assert!(tags.is_empty());
    }
}
