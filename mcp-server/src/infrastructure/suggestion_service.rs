use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Result, bail};
use chrono::{Duration, Utc};
use tokio::io::AsyncWriteExt;
use tokio::sync::broadcast;
use tracing::{info, warn};
use uuid::Uuid;

use crate::adapters::outbound::persistence::{
    agent_store::AgentStore, department_store::DepartmentStore, project_store::ProjectStore,
    suggestion_store::SuggestionStore, task_store::TaskStore,
};
use crate::domain::project::alert::{AlertSeverity, AlertType, ProjectAlert};
use crate::domain::project::episode::{InsightType, LearningInsight};
use crate::domain::project::suggestion::*;
use crate::domain::project::task::{Task, TaskPriority, TaskStatus};
use crate::infrastructure::autonomy_audit::{
    self, AutonomyDecision, AutonomyDecisionType, AutonomyOutcome,
};
use crate::infrastructure::monitoring_service::{MonitoringService, PerformanceAnalysis};
use crate::infrastructure::routing_audit::{self, CandidateScore, RoutingDecision, RoutingReason};

fn clamp_confidence(v: f64) -> f64 {
    v.clamp(0.0, 1.0)
}

pub struct SuggestionService {
    store: SuggestionStore,
    ws_tx: broadcast::Sender<String>,
    monitoring: Option<Arc<MonitoringService>>,
}

impl SuggestionService {
    pub fn new(
        base_dir: PathBuf,
        ws_tx: broadcast::Sender<String>,
        monitoring: Option<Arc<MonitoringService>>,
    ) -> Self {
        Self {
            store: SuggestionStore::new(base_dir),
            ws_tx,
            monitoring,
        }
    }

    pub fn base_dir(&self) -> &PathBuf {
        self.store.base_dir()
    }

    pub async fn list_pending(&self, project_id: &str) -> Result<Vec<Suggestion>> {
        self.store.list_pending(project_id).await
    }

    pub async fn list_history(&self, project_id: &str) -> Result<Vec<Suggestion>> {
        let all = self.store.list_suggestions(project_id).await?;
        Ok(all
            .into_iter()
            .filter(|s| s.status != SuggestionStatus::Pending)
            .collect())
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

        let (exec_result, before_snapshot) =
            match self.execute_suggestion_action(&mut suggestion).await {
                Ok((result, snapshot)) => {
                    info!(suggestion_id, %result, "suggestion executed");
                    (result, Some(snapshot))
                }
                Err(e) => {
                    warn!(suggestion_id, error = %e, "suggestion execution failed");
                    let fail_msg = format!("execution_failed: {e}");
                    suggestion.execution_result = Some(fail_msg.clone());
                    suggestion.executed_at = Some(Utc::now());
                    (fail_msg, None)
                }
            };

        self.store.save_suggestion(&suggestion).await?;
        let _ = self
            .record_suggestion_outcome(&suggestion, &exec_result, before_snapshot)
            .await;
        info!(suggestion_id, "suggestion accepted");
        Ok(suggestion)
    }

    pub async fn dismiss_suggestion(
        &self,
        project_id: &str,
        suggestion_id: &str,
        reason: Option<String>,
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
        suggestion.dismiss_reason = reason;
        self.store.save_suggestion(&suggestion).await?;
        let _ = self
            .record_suggestion_outcome(&suggestion, "dismissed", None)
            .await;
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
                AlertType::FailureRateSpike => ("failure_rate", SuggestedAction::InvestigateAgent),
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

            let confidence = match alert.severity {
                AlertSeverity::Critical => 0.9,
                AlertSeverity::Warning => 0.7,
                AlertSeverity::Info => 0.4,
            };

            let dept_suffix = alert.department_id.as_deref().unwrap_or(project_id);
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
                executed_at: None,
                execution_result: None,
                auto_executed: false,
                confidence: Some(confidence),
                dismiss_reason: None,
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

            let confidence = clamp_confidence(
                ((1.0 - weak.success_rate) * (weak.failure_count as f64 / 50.0).min(1.0)).max(0.3),
            );

            let dedup_key = format!(
                "performance_analysis:weak_spot:{}:{}",
                weak.category, weak.model
            );

            let suggestion = Suggestion {
                id: Uuid::new_v4().to_string(),
                project_id: project_id.to_string(),
                source: SuggestionSource::PerformanceAnalysis,
                category: "weak_spot".to_string(),
                title: format!("Low success rate for {} on {}", weak.category, weak.model),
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
                executed_at: None,
                execution_result: None,
                auto_executed: false,
                confidence: Some(confidence),
                dismiss_reason: None,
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

            let confidence = if insight.evidence_count >= 20 {
                0.9
            } else if insight.evidence_count >= 10 {
                0.7
            } else if insight.evidence_count >= 5 {
                0.5
            } else {
                0.3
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
                executed_at: None,
                execution_result: None,
                auto_executed: false,
                confidence: Some(confidence),
                dismiss_reason: None,
            };

            if self.create_if_not_duplicate(suggestion).await? {
                count += 1;
            }
        }
        Ok(count)
    }

    /// Generate suggestions for tasks that have been pending too long.
    pub async fn generate_from_stale_tasks(&self, project_id: &str, tasks: &[Task]) -> Result<u32> {
        let mut count = 0u32;
        let one_hour_ago = Utc::now() - Duration::hours(1);

        for task in tasks {
            if task.status != TaskStatus::Queued {
                continue;
            }
            if task.created_at >= one_hour_ago {
                continue;
            }

            let hours_overdue = (Utc::now() - task.created_at).num_minutes() as f64 / 60.0 - 1.0;
            let confidence = clamp_confidence((hours_overdue / 5.0).max(0.3));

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
                executed_at: None,
                execution_result: None,
                auto_executed: false,
                confidence: Some(confidence),
                dismiss_reason: None,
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

    // -----------------------------------------------------------------------
    // Execution engine
    // -----------------------------------------------------------------------

    /// Capture before-snapshot for impact tracking.
    fn capture_before_snapshot(&self, suggestion: &Suggestion) -> serde_json::Value {
        serde_json::json!({
            "action": format!("{:?}", suggestion.suggested_action),
            "category": suggestion.category,
            "department_id": suggestion.department_id,
            "captured_at": Utc::now().to_rfc3339(),
        })
    }

    /// Execute the action associated with a suggestion. Updates executed_at and execution_result.
    /// Returns (result_string, before_snapshot) for impact tracking.
    async fn execute_suggestion_action(
        &self,
        suggestion: &mut Suggestion,
    ) -> Result<(String, serde_json::Value)> {
        let before_snapshot = self.capture_before_snapshot(suggestion);
        let result = match suggestion.suggested_action {
            SuggestedAction::CreateTask => self.execute_create_task(suggestion).await?,
            SuggestedAction::InvestigateAgent => self.execute_investigate_agent(suggestion).await?,
            SuggestedAction::RunPatrol => self.execute_run_patrol(suggestion).await?,
            SuggestedAction::ChangeRouting => self.execute_change_routing(suggestion).await?,
            SuggestedAction::ReviewConfig => self.execute_review_config(suggestion).await?,
        };

        suggestion.executed_at = Some(Utc::now());
        suggestion.execution_result = Some(result.clone());
        Ok((result, before_snapshot))
    }

    async fn execute_create_task(&self, suggestion: &Suggestion) -> Result<String> {
        let dept_id = suggestion
            .department_id
            .clone()
            .or_else(|| {
                suggestion
                    .action_payload
                    .get("department_id")
                    .and_then(|v| v.as_str())
                    .map(String::from)
            })
            .unwrap_or_else(|| "unknown".into());

        let base_dir = self.store.base_dir().clone();
        let agent_store = AgentStore::new(base_dir.clone());
        let task_store = TaskStore::new(base_dir);

        let agents = agent_store
            .list_agents(&suggestion.project_id, &dept_id)
            .await
            .unwrap_or_default();
        let agent_id = agents
            .first()
            .map(|a| a.id.clone())
            .unwrap_or_else(|| "unassigned".into());

        let task_id = Uuid::new_v4().to_string();
        let task = Task {
            id: task_id.clone(),
            project_id: suggestion.project_id.clone(),
            department_id: dept_id.clone(),
            proposal_id: None,
            assigned_agent_id: agent_id,
            title: format!("[Auto] {}", suggestion.title),
            description: suggestion.description.clone(),
            status: TaskStatus::Queued,
            priority: map_suggestion_priority(&suggestion.priority),
            result: None,
            created_at: Utc::now(),
            started_at: None,
            completed_at: None,
            retry_count: 0,
            max_retries: 1,
            retry_context: None,
            interactions: Vec::new(),
            continuation_count: 0,
            tags: vec![
                "auto-suggestion".into(),
                format!("suggestion:{}", suggestion.id),
            ],
            category: Some(suggestion.category.clone()),
            depends_on: Vec::new(),
            blocked_reason: None,
            blocked_at: None,
            block_timeout_minutes: 60,
        };

        task_store.save_task(&task).await?;

        let ws_msg = serde_json::json!({
            "type": "task:started",
            "projectId": suggestion.project_id,
            "departmentId": dept_id,
            "taskId": task_id,
            "agentId": task.assigned_agent_id,
            "title": task.title,
        });
        let _ = self.ws_tx.send(ws_msg.to_string());

        Ok(format!("task_created:{task_id}"))
    }

    async fn execute_investigate_agent(&self, suggestion: &Suggestion) -> Result<String> {
        let dept_id = suggestion
            .department_id
            .clone()
            .or_else(|| {
                suggestion
                    .action_payload
                    .get("department_id")
                    .and_then(|v| v.as_str())
                    .map(String::from)
            })
            .unwrap_or_else(|| "unknown".into());

        let base_dir = self.store.base_dir().clone();
        let agent_store = AgentStore::new(base_dir.clone());
        let task_store = TaskStore::new(base_dir);

        let agents = agent_store
            .list_agents(&suggestion.project_id, &dept_id)
            .await
            .unwrap_or_default();
        let agent_id = agents
            .first()
            .map(|a| a.id.clone())
            .unwrap_or_else(|| "unassigned".into());

        let task_id = Uuid::new_v4().to_string();
        let task = Task {
            id: task_id.clone(),
            project_id: suggestion.project_id.clone(),
            department_id: dept_id.clone(),
            proposal_id: None,
            assigned_agent_id: agent_id,
            title: format!("[Investigation] {}", suggestion.title),
            description: suggestion.description.clone(),
            status: TaskStatus::Queued,
            priority: map_suggestion_priority(&suggestion.priority),
            result: None,
            created_at: Utc::now(),
            started_at: None,
            completed_at: None,
            retry_count: 0,
            max_retries: 1,
            retry_context: None,
            interactions: Vec::new(),
            continuation_count: 0,
            tags: vec![
                "auto-suggestion".into(),
                format!("suggestion:{}", suggestion.id),
            ],
            category: Some("investigation".into()),
            depends_on: Vec::new(),
            blocked_reason: None,
            blocked_at: None,
            block_timeout_minutes: 60,
        };

        task_store.save_task(&task).await?;

        let ws_msg = serde_json::json!({
            "type": "task:started",
            "projectId": suggestion.project_id,
            "departmentId": dept_id,
            "taskId": task_id,
            "agentId": task.assigned_agent_id,
            "title": task.title,
        });
        let _ = self.ws_tx.send(ws_msg.to_string());

        Ok(format!("investigation_task_created:{task_id}"))
    }

    async fn execute_run_patrol(&self, suggestion: &Suggestion) -> Result<String> {
        let Some(ref monitoring) = self.monitoring else {
            return Ok("patrol_skipped:no_monitoring_service".into());
        };

        let project_id = &suggestion.project_id;

        if let Some(dept_id) = &suggestion.department_id {
            let result = monitoring.run_patrol(project_id, dept_id).await?;
            return Ok(format!(
                "patrol_completed:department={}:suggestions={}:proposals_created={}",
                dept_id, result.suggestions_count, result.proposals_created
            ));
        }

        // No specific department — patrol all departments
        let base_dir = self.store.base_dir().clone();
        let dept_store = DepartmentStore::new(base_dir);
        let departments = dept_store.list_departments(project_id).await?;

        let mut total_suggestions = 0usize;
        let mut total_proposals = 0usize;

        for dept in &departments {
            match monitoring.run_patrol(project_id, &dept.id).await {
                Ok(result) => {
                    total_suggestions += result.suggestions_count;
                    total_proposals += result.proposals_created;
                }
                Err(e) => {
                    warn!(
                        project_id,
                        department_id = %dept.id,
                        error = %e,
                        "patrol failed for department"
                    );
                }
            }
        }

        Ok(format!(
            "patrol_completed:departments={}:suggestions={}:proposals_created={}",
            departments.len(),
            total_suggestions,
            total_proposals
        ))
    }

    // -----------------------------------------------------------------------
    // Autonomy-based auto-execution
    // -----------------------------------------------------------------------

    /// Determine if a suggestion should be auto-executed at the given autonomy level.
    pub fn should_auto_execute(autonomy_level: u8, suggestion: &Suggestion) -> bool {
        // ChangeRouting requires autonomy_level >= 3 and non-Critical priority
        if suggestion.suggested_action == SuggestedAction::ChangeRouting {
            return autonomy_level >= 3
                && !matches!(suggestion.priority, SuggestionPriority::Critical);
        }
        match autonomy_level {
            0 | 1 => false,
            2 => {
                matches!(
                    suggestion.priority,
                    SuggestionPriority::Low | SuggestionPriority::Medium
                ) && matches!(
                    suggestion.suggested_action,
                    SuggestedAction::CreateTask
                        | SuggestedAction::RunPatrol
                        | SuggestedAction::ReviewConfig
                )
            }
            3 => !matches!(suggestion.priority, SuggestionPriority::Critical),
            _ => true,
        }
    }

    /// Auto-execute all eligible pending suggestions for a project.
    pub async fn auto_execute_eligible(&self, project_id: &str, autonomy_level: u8) -> Result<u32> {
        let pending = self.store.list_pending(project_id).await?;
        let mut count = 0u32;

        for mut s in pending {
            if !Self::should_auto_execute(autonomy_level, &s) {
                continue;
            }

            s.status = SuggestionStatus::AutoExecuted;
            s.auto_executed = true;
            s.resolved_at = Some(Utc::now());

            let (exec_result, before_snapshot) = match self.execute_suggestion_action(&mut s).await
            {
                Ok((result, snapshot)) => {
                    info!(
                        suggestion_id = %s.id,
                        %result,
                        "auto-executed suggestion"
                    );
                    (result, Some(snapshot))
                }
                Err(e) => {
                    warn!(
                        suggestion_id = %s.id,
                        error = %e,
                        "auto-execution failed"
                    );
                    s.execution_result = Some(format!("execution_failed: {e}"));
                    s.executed_at = Some(Utc::now());
                    (format!("execution_failed: {e}"), None)
                }
            };

            self.store.save_suggestion(&s).await?;
            let _ = self
                .record_suggestion_outcome(&s, &exec_result, before_snapshot)
                .await;

            // Record autonomy audit
            let decision = AutonomyDecision {
                id: Uuid::new_v4().to_string(),
                project_id: project_id.to_string(),
                timestamp: Utc::now(),
                decision_type: AutonomyDecisionType::SuggestionAutoExecuted {
                    suggestion_id: s.id.clone(),
                    action: format!("{:?}", s.suggested_action),
                    priority: format!("{}", s.priority),
                    result: exec_result,
                },
                autonomy_level,
                outcome: AutonomyOutcome::Success,
            };
            let _ =
                autonomy_audit::record_decision(self.store.base_dir(), project_id, &decision).await;

            let ws_msg = serde_json::json!({
                "type": "suggestion:auto_executed",
                "projectId": project_id,
                "suggestionId": s.id,
                "action": format!("{:?}", s.suggested_action),
            });
            let _ = self.ws_tx.send(ws_msg.to_string());

            count += 1;
        }

        if count > 0 {
            info!(project_id, count, "auto-executed suggestions");
        }
        Ok(count)
    }

    async fn execute_change_routing(&self, suggestion: &Suggestion) -> Result<String> {
        let category = suggestion
            .action_payload
            .get("category")
            .and_then(|v| v.as_str())
            .unwrap_or("default")
            .to_string();
        let new_model = suggestion
            .action_payload
            .get("model")
            .and_then(|v| v.as_str())
            .unwrap_or("unknown")
            .to_string();

        let base_dir = self.store.base_dir().clone();
        let project_store = ProjectStore::new(base_dir.clone());

        let Some(mut project) = project_store.get_project(&suggestion.project_id).await? else {
            bail!("project not found: {}", suggestion.project_id);
        };

        let old_model = project
            .settings
            .model_routing
            .get(&category)
            .map(|r| r.preferred_model.clone())
            .unwrap_or_else(|| "none".to_string());

        // Demote current preferred to fallback, set new model as preferred
        let rule = project
            .settings
            .model_routing
            .entry(category.clone())
            .or_insert_with(|| crate::domain::project::entities::ModelRoutingRule {
                preferred_model: new_model.clone(),
                fallback_model: None,
                provider_type: None,
                provider_config: None,
                cost_weight: 0.0,
                max_cost_per_task: None,
            });
        rule.fallback_model = Some(old_model.clone());
        rule.preferred_model = new_model.clone();

        project.updated_at = Utc::now();
        project_store.save_project(&project).await?;

        // Record audit log
        let decision = RoutingDecision {
            task_id: format!("suggestion:{}", suggestion.id),
            department_id: suggestion
                .department_id
                .clone()
                .unwrap_or_else(|| "project-level".into()),
            timestamp: Utc::now(),
            difficulty_level: "suggestion-driven".into(),
            selected_model: new_model.clone(),
            selection_reason: RoutingReason::SuggestionDriven {
                suggestion_id: suggestion.id.clone(),
                source: format!("{}", suggestion.source),
            },
            candidates: vec![CandidateScore {
                model_id: new_model.clone(),
                score: 1.0,
                rejected: false,
            }],
        };
        let _ = routing_audit::record_decision(&base_dir, &suggestion.project_id, &decision).await;

        let ws_msg = serde_json::json!({
            "type": "suggestion:routing_changed",
            "projectId": suggestion.project_id,
            "category": category,
            "oldModel": old_model,
            "newModel": new_model,
        });
        let _ = self.ws_tx.send(ws_msg.to_string());

        Ok(format!(
            "routing_changed:category={category}:old={old_model}:new={new_model}"
        ))
    }

    async fn execute_review_config(&self, suggestion: &Suggestion) -> Result<String> {
        let dept_id = suggestion
            .department_id
            .clone()
            .or_else(|| {
                suggestion
                    .action_payload
                    .get("department_id")
                    .and_then(|v| v.as_str())
                    .map(String::from)
            })
            .unwrap_or_else(|| "unknown".into());

        let base_dir = self.store.base_dir().clone();
        let agent_store = AgentStore::new(base_dir.clone());
        let task_store = TaskStore::new(base_dir);

        let agents = agent_store
            .list_agents(&suggestion.project_id, &dept_id)
            .await
            .unwrap_or_default();
        let agent_id = agents
            .first()
            .map(|a| a.id.clone())
            .unwrap_or_else(|| "unassigned".into());

        let task_id = Uuid::new_v4().to_string();
        let task = Task {
            id: task_id.clone(),
            project_id: suggestion.project_id.clone(),
            department_id: dept_id.clone(),
            proposal_id: None,
            assigned_agent_id: agent_id,
            title: format!("[Config Review] {}", suggestion.title),
            description: suggestion.description.clone(),
            status: TaskStatus::Queued,
            priority: map_suggestion_priority(&suggestion.priority),
            result: None,
            created_at: Utc::now(),
            started_at: None,
            completed_at: None,
            retry_count: 0,
            max_retries: 1,
            retry_context: None,
            interactions: Vec::new(),
            continuation_count: 0,
            tags: vec![
                "auto-suggestion".into(),
                "config-review".into(),
                format!("suggestion:{}", suggestion.id),
            ],
            category: Some("config_review".into()),
            depends_on: Vec::new(),
            blocked_reason: None,
            blocked_at: None,
            block_timeout_minutes: 60,
        };

        task_store.save_task(&task).await?;

        let ws_msg = serde_json::json!({
            "type": "task:started",
            "projectId": suggestion.project_id,
            "departmentId": dept_id,
            "taskId": task_id,
            "agentId": task.assigned_agent_id,
            "title": task.title,
        });
        let _ = self.ws_tx.send(ws_msg.to_string());

        Ok(format!("config_review_task_created:{task_id}"))
    }

    /// Record outcome of a suggestion execution to JSONL for learning feedback.
    async fn record_suggestion_outcome(
        &self,
        suggestion: &Suggestion,
        execution_result: &str,
        before_snapshot: Option<serde_json::Value>,
    ) -> Result<()> {
        let outcome = SuggestionOutcome {
            suggestion_id: suggestion.id.clone(),
            project_id: suggestion.project_id.clone(),
            source: suggestion.source.clone(),
            action: suggestion.suggested_action.clone(),
            priority: suggestion.priority.clone(),
            execution_result: execution_result.to_string(),
            auto_executed: suggestion.auto_executed,
            resolved_at: suggestion.resolved_at.unwrap_or_else(Utc::now),
            confidence: suggestion.confidence,
            before_snapshot,
        };

        let base_dir = self.store.base_dir();
        let dir = base_dir
            .join("projects")
            .join(&suggestion.project_id)
            .join("suggestion-outcomes");
        tokio::fs::create_dir_all(&dir).await?;

        let path = dir.join("outcomes.jsonl");
        let line = serde_json::to_string(&outcome)? + "\n";
        let mut file = tokio::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .await?;
        file.write_all(line.as_bytes()).await?;

        Ok(())
    }

    /// Compute aggregate stats over all suggestions for a project.
    pub async fn compute_stats(&self, project_id: &str) -> Result<SuggestionStats> {
        let all = self.store.list_suggestions(project_id).await?;

        let mut pending = 0u32;
        let mut accepted = 0u32;
        let mut dismissed = 0u32;
        let mut auto_executed = 0u32;
        let mut expired = 0u32;
        let mut by_source = std::collections::HashMap::<String, u32>::new();
        let mut by_priority = std::collections::HashMap::<String, u32>::new();
        let mut confidence_sum = 0.0f64;
        let mut confidence_count = 0u32;

        for s in &all {
            match s.status {
                SuggestionStatus::Pending => pending += 1,
                SuggestionStatus::Accepted => accepted += 1,
                SuggestionStatus::Dismissed => dismissed += 1,
                SuggestionStatus::AutoExecuted => auto_executed += 1,
                SuggestionStatus::Expired => expired += 1,
            }
            *by_source.entry(format!("{}", s.source)).or_default() += 1;
            *by_priority.entry(format!("{}", s.priority)).or_default() += 1;
            if let Some(c) = s.confidence {
                confidence_sum += c;
                confidence_count += 1;
            }
        }

        let total = all.len() as u32;
        let resolved = accepted + dismissed;
        let acceptance_rate = if resolved > 0 {
            accepted as f64 / resolved as f64
        } else {
            0.0
        };
        let total_executed = accepted + auto_executed;
        let auto_execution_rate = if total_executed > 0 {
            auto_executed as f64 / total_executed as f64
        } else {
            0.0
        };
        let avg_confidence = if confidence_count > 0 {
            confidence_sum / confidence_count as f64
        } else {
            0.0
        };

        // Read impacts for avg_improvement_pct
        let impacts = self.read_impacts(project_id).await;
        let impact_measured_count = impacts.len() as u32;
        let avg_improvement_pct = if impacts.is_empty() {
            0.0
        } else {
            impacts.iter().map(|i| i.improvement_pct).sum::<f64>() / impacts.len() as f64
        };

        Ok(SuggestionStats {
            total,
            pending,
            accepted,
            dismissed,
            auto_executed,
            expired,
            acceptance_rate,
            auto_execution_rate,
            by_source,
            by_priority,
            avg_confidence,
            avg_improvement_pct,
            impact_measured_count,
        })
    }

    /// Read impacts from JSONL file.
    async fn read_impacts(&self, project_id: &str) -> Vec<SuggestionImpact> {
        let path = self
            .store
            .base_dir()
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

    /// Public accessor for impacts (used by routes).
    pub async fn list_impacts(&self, project_id: &str) -> Vec<SuggestionImpact> {
        self.read_impacts(project_id).await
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

fn map_suggestion_priority(p: &SuggestionPriority) -> TaskPriority {
    match p {
        SuggestionPriority::Critical => TaskPriority::Critical,
        SuggestionPriority::High => TaskPriority::High,
        SuggestionPriority::Medium => TaskPriority::Normal,
        SuggestionPriority::Low => TaskPriority::Low,
    }
}
