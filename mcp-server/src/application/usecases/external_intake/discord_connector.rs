use anyhow::{Context, Result};
use reqwest::Client;
use serde::Serialize;

/// Sends task notifications to a Discord channel via webhook.
pub struct DiscordConnector {
    client: Client,
    webhook_url: String,
}

#[derive(Serialize)]
struct DiscordWebhook {
    #[serde(skip_serializing_if = "Option::is_none")]
    content: Option<String>,
    embeds: Vec<DiscordEmbed>,
}

#[derive(Serialize)]
struct DiscordEmbed {
    title: String,
    description: String,
    color: u32,
    fields: Vec<DiscordField>,
}

#[derive(Serialize)]
struct DiscordField {
    name: String,
    value: String,
    inline: bool,
}

impl DiscordConnector {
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
        let webhook = DiscordWebhook {
            content: None,
            embeds: vec![DiscordEmbed {
                title: format!("Task Completed: {task_title}"),
                description: summary.chars().take(1024).collect(),
                color: 0x4CAF50, // green
                fields: vec![
                    DiscordField {
                        name: "Project".to_string(),
                        value: project_name.to_string(),
                        inline: true,
                    },
                    DiscordField {
                        name: "Department".to_string(),
                        value: department_name.to_string(),
                        inline: true,
                    },
                    DiscordField {
                        name: "Task ID".to_string(),
                        value: format!("`{task_id}`"),
                        inline: false,
                    },
                ],
            }],
        };
        self.send(&webhook).await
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
        let webhook = DiscordWebhook {
            content: None,
            embeds: vec![DiscordEmbed {
                title: format!("Task Failed: {task_title}"),
                description: error.chars().take(1024).collect(),
                color: 0xF44336, // red
                fields: vec![
                    DiscordField {
                        name: "Project".to_string(),
                        value: project_name.to_string(),
                        inline: true,
                    },
                    DiscordField {
                        name: "Department".to_string(),
                        value: department_name.to_string(),
                        inline: true,
                    },
                    DiscordField {
                        name: "Task ID".to_string(),
                        value: format!("`{task_id}`"),
                        inline: false,
                    },
                ],
            }],
        };
        self.send(&webhook).await
    }

    async fn send(&self, webhook: &DiscordWebhook) -> Result<()> {
        let resp = self
            .client
            .post(&self.webhook_url)
            .json(webhook)
            .send()
            .await
            .context("Failed to send Discord notification")?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            anyhow::bail!("Discord webhook returned {status}: {body}");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connector_creation() {
        let c = DiscordConnector::new("https://discord.com/api/webhooks/123/abc");
        assert!(!c.webhook_url.is_empty());
    }
}
