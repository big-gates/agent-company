use anyhow::{Context, Result};
use reqwest::Client;
use serde::Serialize;

/// Sends task notifications to a Slack channel via incoming webhook.
pub struct SlackConnector {
    client: Client,
    webhook_url: String,
}

#[derive(Serialize)]
struct SlackMessage {
    text: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    blocks: Vec<SlackBlock>,
}

#[derive(Serialize)]
struct SlackBlock {
    r#type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<SlackText>,
}

#[derive(Serialize)]
struct SlackText {
    r#type: String,
    text: String,
}

impl SlackConnector {
    pub fn new(webhook_url: impl Into<String>) -> Self {
        Self {
            client: Client::new(),
            webhook_url: webhook_url.into(),
        }
    }

    /// Notify task completion.
    pub async fn notify_task_completed(
        &self,
        project_name: &str,
        department_name: &str,
        task_title: &str,
        task_id: &str,
        summary: &str,
    ) -> Result<()> {
        let message = SlackMessage {
            text: format!("[{project_name}] Task completed: {task_title}"),
            blocks: vec![
                SlackBlock {
                    r#type: "header".to_string(),
                    text: Some(SlackText {
                        r#type: "plain_text".to_string(),
                        text: format!("Task Completed: {task_title}"),
                    }),
                },
                SlackBlock {
                    r#type: "section".to_string(),
                    text: Some(SlackText {
                        r#type: "mrkdwn".to_string(),
                        text: format!(
                            "*Project:* {project_name}\n*Department:* {department_name}\n*Task ID:* `{task_id}`\n*Summary:* {summary}"
                        ),
                    }),
                },
            ],
        };
        self.send(&message).await
    }

    /// Notify task failure.
    pub async fn notify_task_failed(
        &self,
        project_name: &str,
        department_name: &str,
        task_title: &str,
        task_id: &str,
        error: &str,
    ) -> Result<()> {
        let message = SlackMessage {
            text: format!("[{project_name}] Task failed: {task_title}"),
            blocks: vec![
                SlackBlock {
                    r#type: "header".to_string(),
                    text: Some(SlackText {
                        r#type: "plain_text".to_string(),
                        text: format!("Task Failed: {task_title}"),
                    }),
                },
                SlackBlock {
                    r#type: "section".to_string(),
                    text: Some(SlackText {
                        r#type: "mrkdwn".to_string(),
                        text: format!(
                            "*Project:* {project_name}\n*Department:* {department_name}\n*Task ID:* `{task_id}`\n*Error:* {error}"
                        ),
                    }),
                },
            ],
        };
        self.send(&message).await
    }

    async fn send(&self, message: &SlackMessage) -> Result<()> {
        let resp = self
            .client
            .post(&self.webhook_url)
            .json(message)
            .send()
            .await
            .context("Failed to send Slack notification")?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            anyhow::bail!("Slack webhook returned {status}: {body}");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connector_creation() {
        let c = SlackConnector::new("https://hooks.slack.com/services/T/B/X");
        assert!(!c.webhook_url.is_empty());
    }
}
