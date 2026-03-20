use std::path::PathBuf;

use anyhow::{Result, bail};
use chrono::{Duration, Utc};
use tokio::sync::broadcast;
use tracing::info;
use uuid::Uuid;

use crate::adapters::outbound::persistence::suggestion_store::SuggestionStore;
use crate::domain::project::alert::{AlertSeverity, AlertType, ProjectAlert};
use crate::domain::project::episode::{InsightType, LearningInsight};
use crate::domain::project::suggestion::*;
use crate::domain::project::task::{Task, TaskStatus};
use crate::infrastructure::monitoring_service::PerformanceAnalysis;

pub struct SuggestionService {
    store: SuggestionStore,
    ws_tx: broadcast::Sender<String>,
}

impl SuggestionService {
    pub fn new(base_dir: PathBuf, ws_tx: broadcast::Sender<String>) -> Self {
        Self {
            store: SuggestionStore::new(base_dir),
            ws_tx,
        }
    }

    pub async fn list_pending(&self, project_id: &str) -> Result<Vec<Suggestion>> {
        self.store.list_pending(project_id).await
    }

    pub async fn accept_suggestion(
        &self,
        project_id: &str,
        suggestion_id: &str,
    ) -> Result<Suggestion> {
        let Some(mut suggestion) = self.store.get_suggestion(project_id, suggestion_id).await?
        else {
            bail!("suggestion not found: {suggestion_id}");
        };
        if suggestion.status != SuggestionStatus::Pending {
            bail!(
                "suggestion {suggestion_id} is not pending (status: {:?})",
                suggestion.status
            );
        }
        suggestion.status = SuggestionStatus::Accepted;
        suggestion.resolved_at = Some(Utc::now());
        self.store.save_suggestion(&suggestion).await?;
        info!(suggestion_id, "suggestion accepted");
        Ok(suggestion)
    }

    pub async fn dismiss_suggestion(
        &self,
        project_id: &str,
        suggestion_id: &str,
    ) -> Result<Suggestion> {
        let Some(mut suggestion) = self.store.get_suggestion(project_id, suggestion_id).await?
        else {
            bail!("suggestion not found: {suggestion_id}");
        };
        if suggestion.status != SuggestionStatus::Pending {
            bail!(
                "suggestion {suggestion_id} is not pending (status: {:?})",
                suggestion.status
            );
        }
        suggestion.status = SuggestionStatus::Dismissed;
        suggestion.resolved_at = Some(Utc::now());
        self.store.save_suggestion(&suggestion).await?;
        info!(suggestion_id, "suggestion dismissed");
        Ok(suggestion)
    }

    /// Generate suggestions from anomaly detection alerts.
    pub async fn generate_from_anomalies(
        &self,
        project_id: &str,
        alerts: &[ProjectAlert],
    ) -> Result<u32> {
        let mut count = 0u32;
        for alert in alerts {
            let (category, action) = match alert.alert_type {
                AlertType::FailureRateSpike => {
                    ("failure_rate", SuggestedAction::InvestigateAgent)
                }
                AlertType::DurationAnomaly => ("duration_anomaly", SuggestedAction::ReviewConfig),
                AlertType::BudgetBurnRate => ("budget_burn_rate", SuggestedAction::ReviewConfig),
                AlertType::AgentDegradation => {
                    ("agent_degradation", SuggestedAction::InvestigateAgent)
                }
            };

            let priority = match alert.severity {
                AlertSeverity::Critical => SuggestionPriority::Critical,
                AlertSeverity::Warning => SuggestionPriority::High,
                AlertSeverity::Info => SuggestionPriority::Medium,
            };

            let dept_suffix = alert
                .department_id
                .as_deref()
                .unwrap_or(project_id);
            let dedup_key = format!("anomaly_detection:{category}:{dept_suffix}");

            let suggestion = Suggestion {
                id: Uuid::new_v4().to_string(),
                project_id: project_id.to_string(),
                source: SuggestionSource::AnomalyDetection,
                category: category.to_string(),
                title: alert.title.clone(),
                description: alert.description.clone(),
                priority,
                suggested_action: action,
                action_payload: serde_json::json!({
                    "alert_id": alert.id,
                    "alert_type": format!("{}", alert.alert_type),
                }),
                status: SuggestionStatus::Pending,
                dedup_key,
                department_id: alert.department_id.clone(),
                agent_id: alert.agent_id.clone(),
                created_at: Utc::now(),
                resolved_at: None,
            };

            if self.create_if_not_duplicate(suggestion).await? {
                count += 1;
            }
        }
        Ok(count)
    }

    /// Generate suggestions from performance analysis weak spots.
    pub async fn generate_from_performance(
        &self,
        project_id: &str,
        analysis: &PerformanceAnalysis,
    ) -> Result<u32> {
        let mut count = 0u32;
        for weak in &analysis.weak_spots {
            let action = if weak.success_rate < 0.3 {
                SuggestedAction::ChangeRouting
            } else {
                SuggestedAction::CreateTask
            };

            let priority = if weak.success_rate < 0.3 {
                SuggestionPriority::High
            } else {
                SuggestionPriority::Medium
            };

            let dedup_key = format!(
                "performance_analysis:weak_spot:{}:{}",
                weak.category, weak.model
            );

            let suggestion = Suggestion {
                id: Uuid::new_v4().to_string(),
                project_id: project_id.to_string(),
                source: SuggestionSource::PerformanceAnalysis,
                category: "weak_spot".to_string(),
                title: format!(
                    "Low success rate for {} on {}",
                    weak.category, weak.model
                ),
                description: format!(
                    "Category '{}' with model '{}' has {:.0}% success rate ({} failures). Top errors: {}",
                    weak.category,
                    weak.model,
                    weak.success_rate * 100.0,
                    weak.failure_count,
                    weak.common_errors.join(", "),
                ),
                priority,
                suggested_action: action,
                action_payload: serde_json::json!({
                    "category": weak.category,
                    "model": weak.model,
                    "success_rate": weak.success_rate,
                }),
                status: SuggestionStatus::Pending,
                dedup_key,
                department_id: None,
                agent_id: None,
                created_at: Utc::now(),
                resolved_at: None,
            };

            if self.create_if_not_duplicate(suggestion).await? {
                count += 1;
            }
        }
        Ok(count)
    }

    /// Generate suggestions from learning insights.
    pub async fn generate_from_insights(
        &self,
        project_id: &str,
        insights: &[LearningInsight],
    ) -> Result<u32> {
        let mut count = 0u32;
        for insight in insights {
            let (action, priority) = match insight.insight_type {
                InsightType::FailurePattern => {
                    (SuggestedAction::CreateTask, SuggestionPriority::High)
                }
                InsightType::DurationAnomaly => {
                    (SuggestedAction::ReviewConfig, SuggestionPriority::Medium)
                }
                _ => (SuggestedAction::ReviewConfig, SuggestionPriority::Low),
            };

            let dedup_key = format!(
                "learning_insight:{:?}:{}",
                insight.insight_type, insight.department_id
            );

            let suggestion = Suggestion {
                id: Uuid::new_v4().to_string(),
                project_id: project_id.to_string(),
                source: SuggestionSource::LearningInsight,
                category: format!("{:?}", insight.insight_type).to_ascii_lowercase(),
                title: format!(
                    "Learning insight: {:?} in {}",
                    insight.insight_type, insight.department_id
                ),
                description: insight.description.clone(),
                priority,
                suggested_action: action,
                action_payload: serde_json::json!({
                    "insight_id": insight.id,
                    "department_id": insight.department_id,
                    "evidence_count": insight.evidence_count,
                }),
                status: SuggestionStatus::Pending,
                dedup_key,
                department_id: Some(insight.department_id.clone()),
                agent_id: None,
                created_at: Utc::now(),
                resolved_at: None,
            };

            if self.create_if_not_duplicate(suggestion).await? {
                count += 1;
            }
        }
        Ok(count)
    }

    /// Generate suggestions for tasks that have been pending too long.
    pub async fn generate_from_stale_tasks(
        &self,
        project_id: &str,
        tasks: &[Task],
    ) -> Result<u32> {
        let mut count = 0u32;
        let one_hour_ago = Utc::now() - Duration::hours(1);

        for task in tasks {
            if task.status != TaskStatus::Queued {
                continue;
            }
            if task.created_at >= one_hour_ago {
                continue;
            }

            let dedup_key = format!("stale_task:pending:{}", task.id);

            let suggestion = Suggestion {
                id: Uuid::new_v4().to_string(),
                project_id: project_id.to_string(),
                source: SuggestionSource::StaleTask,
                category: "stale_task".to_string(),
                title: format!("Stale task: {}", task.title),
                description: format!(
                    "Task '{}' has been pending since {}",
                    task.title, task.created_at
                ),
                priority: SuggestionPriority::Medium,
                suggested_action: SuggestedAction::InvestigateAgent,
                action_payload: serde_json::json!({
                    "task_id": task.id,
                    "department_id": task.department_id,
                }),
                status: SuggestionStatus::Pending,
                dedup_key,
                department_id: Some(task.department_id.clone()),
                agent_id: Some(task.assigned_agent_id.clone()),
                created_at: Utc::now(),
                resolved_at: None,
            };

            if self.create_if_not_duplicate(suggestion).await? {
                count += 1;
            }
        }
        Ok(count)
    }

    /// Expire suggestions that have been pending for more than 24 hours.
    pub async fn expire_old_suggestions(&self, project_id: &str) -> Result<u32> {
        let pending = self.store.list_pending(project_id).await?;
        let cutoff = Utc::now() - Duration::hours(24);
        let mut count = 0u32;

        for mut suggestion in pending {
            if suggestion.created_at < cutoff {
                suggestion.status = SuggestionStatus::Expired;
                suggestion.resolved_at = Some(Utc::now());
                self.store.save_suggestion(&suggestion).await?;
                count += 1;
            }
        }

        if count > 0 {
            info!(project_id, count, "expired old suggestions");
        }
        Ok(count)
    }

    /// Create a suggestion only if no pending duplicate (by dedup_key) exists.
    /// Returns true if created, false if duplicate found.
    async fn create_if_not_duplicate(&self, suggestion: Suggestion) -> Result<bool> {
        if self
            .store
            .find_by_dedup_key(&suggestion.project_id, &suggestion.dedup_key)
            .await?
            .is_some()
        {
            return Ok(false);
        }

        let ws_msg = serde_json::json!({
            "type": "suggestion:new",
            "projectId": suggestion.project_id,
            "suggestion": suggestion,
        });
        self.store.save_suggestion(&suggestion).await?;
        let _ = self.ws_tx.send(ws_msg.to_string());
        Ok(true)
    }
}
