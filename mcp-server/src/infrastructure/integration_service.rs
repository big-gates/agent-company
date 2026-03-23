use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::Mutex;

use crate::adapters::outbound::persistence::{
    agent_store::AgentStore, project_store::ProjectStore,
};
use crate::application::usecases::task_execution::scheduler::TaskScheduler;
use crate::domain::project::task::*;

use super::project_service::infer_task_category;

// ---------------------------------------------------------------------------
// IntegrationService
// ---------------------------------------------------------------------------

/// Handles external integrations (GitHub polling, webhooks, etc.)
pub struct IntegrationService {
    base_dir: PathBuf,
    /// Tracks processed GitHub issue numbers per project (to avoid duplicates).
    github_processed: Arc<Mutex<HashMap<String, HashSet<u64>>>>,
}

impl IntegrationService {
    pub fn new(
        base_dir: PathBuf,
        github_processed: Arc<Mutex<HashMap<String, HashSet<u64>>>>,
    ) -> Self {
        Self {
            base_dir,
            github_processed,
        }
    }

    fn project_store(&self) -> ProjectStore {
        ProjectStore::new(self.base_dir.clone())
    }

    fn agent_store(&self) -> AgentStore {
        AgentStore::new(self.base_dir.clone())
    }

    /// Start a background polling loop that fetches GitHub issues and creates tasks.
    pub fn start_github_polling(
        self: &Arc<Self>,
        project_id: &str,
        scheduler: Arc<TaskScheduler>,
        task_store_base: PathBuf,
    ) {
        let project_id = project_id.to_string();
        let svc = Arc::clone(self);

        tokio::spawn(async move {
            // Load project to get config
            let project = match svc.project_store().get_project(&project_id).await {
                Ok(Some(p)) => p,
                _ => {
                    tracing::warn!(project_id = %project_id, "GitHub polling: project not found");
                    return;
                }
            };

            let config = match project.settings.github_config {
                Some(c) => c,
                None => {
                    tracing::info!(project_id = %project_id, "GitHub polling: no config, skipping");
                    return;
                }
            };

            let connector = crate::application::usecases::external_intake::github_connector::GitHubConnector::new(config.clone());
            let poll_interval = Duration::from_secs(config.poll_interval_sec.max(60));

            tracing::info!(
                project_id = %project_id,
                repo = %config.repo,
                interval_sec = poll_interval.as_secs(),
                "Starting GitHub polling loop"
            );

            let task_store =
                crate::adapters::outbound::persistence::task_store::TaskStore::new(task_store_base);

            loop {
                match connector.fetch_open_issues().await {
                    Ok(issues) => {
                        let mut processed = svc.github_processed.lock().await;
                        let seen = processed.entry(project_id.clone()).or_default();

                        for issue in &issues {
                            if seen.contains(&issue.number) {
                                continue;
                            }

                            let dept_id = match connector.route_issue_to_department(issue) {
                                Some(d) => d,
                                None => {
                                    tracing::debug!(
                                        issue = issue.number,
                                        "GitHub issue has no matching department label"
                                    );
                                    continue;
                                }
                            };

                            let (title, description, tags) = connector.issue_to_task_fields(issue);

                            // Find an agent in the target department
                            let agents = svc
                                .agent_store()
                                .list_agents(&project_id, &dept_id)
                                .await
                                .unwrap_or_default();
                            let agent_id = agents.first().map(|a| a.id.clone()).unwrap_or_default();

                            let category = infer_task_category(&title, &description);

                            let now = chrono::Utc::now();
                            let resolved_category = category;
                            let task = Task {
                                id: uuid::Uuid::new_v4().to_string(),
                                project_id: project_id.to_string(),
                                department_id: dept_id.clone(),
                                proposal_id: None,
                                assigned_agent_id: agent_id,
                                title: title.clone(),
                                description,
                                status: TaskStatus::Queued,
                                priority: TaskPriority::Normal,
                                result: None,
                                created_at: now,
                                started_at: None,
                                completed_at: None,
                                retry_count: 0,
                                max_retries: 1,
                                retry_context: None,
                                interactions: vec![],
                                continuation_count: 0,
                                tags,
                                category: resolved_category,
                                depends_on: vec![],
                                blocked_reason: None,
                                blocked_at: None,
                                block_timeout_minutes: 60,
                            };

                            match task_store.save_task(&task).await {
                                Ok(()) => {
                                    scheduler
                                        .enqueue(&dept_id, &task.id, TaskPriority::Normal, now)
                                        .await;
                                    seen.insert(issue.number);
                                    tracing::info!(
                                        issue = issue.number,
                                        task_id = %task.id,
                                        dept_id = %dept_id,
                                        "Created task from GitHub issue"
                                    );

                                    // Comment on the issue
                                    let comment = format!(
                                        "\u{1f916} Task created: `{}` in department `{}`\nTask ID: `{}`",
                                        title, dept_id, task.id
                                    );
                                    if let Err(e) =
                                        connector.add_comment(issue.number, &comment).await
                                    {
                                        tracing::warn!(error = %e, "Failed to comment on GitHub issue");
                                    }

                                    // Add processing label
                                    let mut labels: Vec<String> =
                                        issue.labels.iter().map(|l| l.name.clone()).collect();
                                    labels.push("agent-processing".to_string());
                                    if let Err(e) =
                                        connector.update_labels(issue.number, &labels).await
                                    {
                                        tracing::warn!(error = %e, "Failed to update GitHub labels");
                                    }
                                }
                                Err(e) => {
                                    tracing::warn!(
                                        error = %e,
                                        issue = issue.number,
                                        "Failed to create task from GitHub issue"
                                    );
                                }
                            }
                        }
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, "GitHub polling fetch failed");
                    }
                }

                tokio::time::sleep(poll_interval).await;
            }
        });
    }
}
