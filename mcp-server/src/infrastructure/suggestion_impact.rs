use std::path::PathBuf;

use anyhow::Result;
use chrono::{Duration, Utc};
use tokio::io::AsyncWriteExt;
use tracing::{info, warn};

use crate::adapters::outbound::persistence::task_store::TaskStore;
use crate::domain::project::suggestion::{SuggestedAction, SuggestionImpact, SuggestionOutcome};
use crate::domain::project::task::TaskStatus;

pub struct SuggestionImpactTracker {
    base_dir: PathBuf,
}

impl SuggestionImpactTracker {
    pub fn new(base_dir: PathBuf) -> Self {
        Self { base_dir }
    }

    /// Check executed suggestions that were resolved >=1h ago and haven't been impact-measured yet.
    pub async fn check_executed_suggestions(&self, project_id: &str) -> Result<u32> {
        let outcomes = self.read_outcomes(project_id).await;
        let existing_impacts = self.read_impacts(project_id).await;
        let measured_ids: std::collections::HashSet<String> = existing_impacts
            .iter()
            .map(|i| i.suggestion_id.clone())
            .collect();

        let cutoff = Utc::now() - Duration::hours(1);
        let mut count = 0u32;

        for outcome in &outcomes {
            // Skip already measured, dismissed, or too recent
            if measured_ids.contains(&outcome.suggestion_id) {
                continue;
            }
            if outcome.execution_result == "dismissed" {
                continue;
            }
            if outcome.resolved_at > cutoff {
                continue;
            }

            let before_metrics = outcome
                .before_snapshot
                .clone()
                .unwrap_or(serde_json::json!({}));

            let (after_metrics, improvement_pct) = self
                .measure_impact(&outcome.action, project_id, outcome)
                .await;

            let impact = SuggestionImpact {
                suggestion_id: outcome.suggestion_id.clone(),
                project_id: project_id.to_string(),
                action: outcome.action.clone(),
                before_metrics,
                after_metrics,
                measured_at: Utc::now(),
                improvement_pct,
            };

            if let Err(e) = self.record_impact(project_id, &impact).await {
                warn!(
                    suggestion_id = %outcome.suggestion_id,
                    error = %e,
                    "failed to record impact"
                );
                continue;
            }
            count += 1;
        }

        if count > 0 {
            info!(project_id, count, "measured suggestion impacts");
        }
        Ok(count)
    }

    async fn measure_impact(
        &self,
        action: &SuggestedAction,
        project_id: &str,
        outcome: &SuggestionOutcome,
    ) -> (serde_json::Value, f64) {
        match action {
            SuggestedAction::CreateTask
            | SuggestedAction::InvestigateAgent
            | SuggestedAction::ReviewConfig => {
                // Check if the created task completed
                let task_id = self.extract_task_id(&outcome.execution_result);
                if let Some(tid) = task_id {
                    let task_store = TaskStore::new(self.base_dir.clone());
                    // Find the task across departments
                    if let Some(task) = self.find_task(&task_store, project_id, &tid).await {
                        let completed = matches!(task.status, TaskStatus::Completed);
                        let improvement = if completed { 100.0 } else { 0.0 };
                        return (
                            serde_json::json!({
                                "task_id": tid,
                                "task_status": format!("{:?}", task.status),
                                "completed": completed,
                            }),
                            improvement,
                        );
                    }
                }
                (serde_json::json!({"status": "task_not_found"}), 0.0)
            }
            SuggestedAction::RunPatrol => {
                // Count proposals generated from patrol result
                let proposals = self.count_patrol_proposals(&outcome.execution_result);
                let improvement = if proposals > 0 { 50.0 } else { 0.0 };
                (
                    serde_json::json!({
                        "proposals_generated": proposals,
                    }),
                    improvement,
                )
            }
            SuggestedAction::ChangeRouting => {
                // Routing change impact — positive by default since it was applied
                (
                    serde_json::json!({
                        "routing_applied": true,
                    }),
                    25.0,
                )
            }
        }
    }

    fn extract_task_id(&self, execution_result: &str) -> Option<String> {
        for prefix in &[
            "task_created:",
            "investigation_task_created:",
            "config_review_task_created:",
        ] {
            if let Some(id) = execution_result.strip_prefix(prefix) {
                return Some(id.to_string());
            }
        }
        None
    }

    fn count_patrol_proposals(&self, execution_result: &str) -> usize {
        if let Some(rest) = execution_result.strip_prefix("patrol_completed:") {
            for segment in rest.split(':') {
                if let Some(val) = segment.strip_prefix("proposals_created=") {
                    return val.parse().unwrap_or(0);
                }
            }
        }
        0
    }

    async fn find_task(
        &self,
        task_store: &TaskStore,
        project_id: &str,
        task_id: &str,
    ) -> Option<crate::domain::project::task::Task> {
        let dept_store =
            crate::adapters::outbound::persistence::department_store::DepartmentStore::new(
                self.base_dir.clone(),
            );
        let departments = dept_store.list_departments(project_id).await.ok()?;
        for dept in &departments {
            let tasks = task_store
                .list_tasks(project_id, &dept.id)
                .await
                .unwrap_or_default();
            if let Some(task) = tasks.into_iter().find(|t| t.id == task_id) {
                return Some(task);
            }
        }
        None
    }

    async fn read_outcomes(&self, project_id: &str) -> Vec<SuggestionOutcome> {
        let path = self
            .base_dir
            .join("projects")
            .join(project_id)
            .join("suggestion-outcomes")
            .join("outcomes.jsonl");
        let Ok(content) = tokio::fs::read_to_string(&path).await else {
            return Vec::new();
        };
        content
            .lines()
            .filter_map(|line| serde_json::from_str::<SuggestionOutcome>(line).ok())
            .collect()
    }

    async fn read_impacts(&self, project_id: &str) -> Vec<SuggestionImpact> {
        let path = self
            .base_dir
            .join("projects")
            .join(project_id)
            .join("suggestion-outcomes")
            .join("impacts.jsonl");
        let Ok(content) = tokio::fs::read_to_string(&path).await else {
            return Vec::new();
        };
        content
            .lines()
            .filter_map(|line| serde_json::from_str::<SuggestionImpact>(line).ok())
            .collect()
    }

    async fn record_impact(&self, project_id: &str, impact: &SuggestionImpact) -> Result<()> {
        let dir = self
            .base_dir
            .join("projects")
            .join(project_id)
            .join("suggestion-outcomes");
        tokio::fs::create_dir_all(&dir).await?;

        let path = dir.join("impacts.jsonl");
        let line = serde_json::to_string(impact)? + "\n";
        let mut file = tokio::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .await?;
        file.write_all(line.as_bytes()).await?;
        Ok(())
    }
}
