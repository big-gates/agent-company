use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result};
use chrono::Utc;
use serde::Serialize;
use tokio::sync::broadcast;

use crate::adapters::outbound::persistence::{
    agent_store::AgentStore, department_store::DepartmentStore, episode_store::EpisodeStore,
    project_store::ProjectStore, proposal_store::ProposalStore, task_store::TaskStore,
};
use crate::domain::project::entities::*;
use crate::domain::project::episode::EpisodeOutcome;
use crate::domain::project::task::*;
use crate::infrastructure::cost_tracker::CostTracker;
use crate::infrastructure::health_checker::HealthChecker;

// ---------------------------------------------------------------------------
// Dashboard types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct DashboardData {
    pub project_id: String,
    pub project_name: String,
    pub settings: ProjectSettings,
    pub departments: Vec<DepartmentData>,
    pub pending_proposals: u32,
    pub active_tasks: u32,
    pub total_tasks: u32,
    pub failed_tasks: u32,
    pub total_agents: u32,
    pub working_agents: u32,
    pub success_rate: f64,
    pub department_analytics: Vec<crate::application::dto::project::DepartmentAnalytics>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DepartmentData {
    pub department: Department,
    pub agents: Vec<Agent>,
    pub active_tasks: u32,
}

// ---------------------------------------------------------------------------
// E-5: Performance analysis types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct PerformanceAnalysis {
    pub project_id: String,
    pub analyzed_at: chrono::DateTime<chrono::Utc>,
    pub total_episodes: u32,
    pub weak_spots: Vec<WeakSpot>,
    pub strong_spots: Vec<StrongSpot>,
    pub recommendations: Vec<EvolutionRecommendation>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WeakSpot {
    pub category: String,
    pub model: String,
    pub success_rate: f64,
    pub failure_count: u32,
    pub common_errors: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct StrongSpot {
    pub category: String,
    pub model: String,
    pub success_rate: f64,
    pub task_count: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct EvolutionRecommendation {
    pub recommendation_type: EvolutionRecommendationType,
    pub category: String,
    pub description: String,
    pub confidence: f64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EvolutionRecommendationType {
    ModelSwitch,
    PromptImprovement,
    EscalationNeeded,
}

// ---------------------------------------------------------------------------
// MonitoringService
// ---------------------------------------------------------------------------

/// Handles health checks, anomaly detection, alerts, dashboard aggregation,
/// timeline events, health reports, and autonomy metrics.
pub struct MonitoringService {
    base_dir: PathBuf,
    ws_tx: broadcast::Sender<String>,
    health_checker: Arc<HealthChecker>,
    cost_tracker: CostTracker,
}

impl MonitoringService {
    pub fn new(
        base_dir: PathBuf,
        ws_tx: broadcast::Sender<String>,
        health_checker: Arc<HealthChecker>,
        cost_tracker: CostTracker,
    ) -> Self {
        Self {
            base_dir,
            ws_tx,
            health_checker,
            cost_tracker,
        }
    }

    fn project_store(&self) -> ProjectStore {
        ProjectStore::new(self.base_dir.clone())
    }

    fn department_store(&self) -> DepartmentStore {
        DepartmentStore::new(self.base_dir.clone())
    }

    fn agent_store(&self) -> AgentStore {
        AgentStore::new(self.base_dir.clone())
    }

    fn proposal_store(&self) -> ProposalStore {
        ProposalStore::new(self.base_dir.clone())
    }

    fn task_store(&self) -> TaskStore {
        TaskStore::new(self.base_dir.clone())
    }

    pub fn health_checker(&self) -> &Arc<HealthChecker> {
        &self.health_checker
    }

    /// D-12: Auto anomaly detection after episode recording.
    pub async fn auto_detect_and_alert(&self, project_id: &str) {
        use crate::infrastructure::anomaly_detector;

        let departments = self
            .department_store()
            .list_departments(project_id)
            .await
            .unwrap_or_default();
        let ep_store = EpisodeStore::new(self.base_dir.clone());
        let episodes = ep_store
            .list_all_project_episodes(project_id)
            .await
            .unwrap_or_default();

        let budget_limit = self
            .project_store()
            .get_project(project_id)
            .await
            .ok()
            .flatten()
            .and_then(|p| p.settings.budget_config)
            .and_then(|b| b.monthly_limit_usd);
        let current_cost = self
            .cost_tracker
            .get_monthly_total(project_id)
            .await
            .unwrap_or(0.0);

        let new_alerts = anomaly_detector::detect_anomalies(
            &self.base_dir,
            project_id,
            &departments,
            &episodes,
            budget_limit,
            current_cost,
        )
        .await;

        for alert in &new_alerts {
            if anomaly_detector::record_alert(&self.base_dir, alert)
                .await
                .is_ok()
            {
                let ws_event = serde_json::json!({
                    "type": "alert:new",
                    "projectId": project_id,
                    "alertId": alert.id,
                    "alertType": alert.alert_type.to_string(),
                    "severity": alert.severity.to_string(),
                    "title": alert.title,
                });
                let _ = self.ws_tx.send(ws_event.to_string());
            }
        }
    }

    /// Build an aggregated dashboard view for a project.
    pub async fn get_dashboard_summary(&self, project_id: &str) -> Result<DashboardData> {
        let project = self
            .project_store()
            .get_project(project_id)
            .await?
            .with_context(|| format!("project not found: {project_id}"))?;

        let departments = self
            .department_store()
            .list_departments(project_id)
            .await
            .unwrap_or_default();

        let mut dept_data = Vec::new();
        let mut total_tasks: u32 = 0;
        let mut active_tasks: u32 = 0;
        let mut failed_tasks: u32 = 0;
        let mut total_agents: u32 = 0;
        let mut completed_tasks: u32 = 0;
        let mut department_analytics = Vec::new();

        for dept in &departments {
            let agents = self
                .agent_store()
                .list_agents(project_id, &dept.id)
                .await
                .unwrap_or_default();
            let tasks = self
                .task_store()
                .list_tasks(project_id, &dept.id)
                .await
                .unwrap_or_default();

            let dept_total = tasks.len() as u32;
            let dept_active = tasks
                .iter()
                .filter(|t| {
                    matches!(
                        t.status,
                        TaskStatus::Running | TaskStatus::Queued | TaskStatus::WaitingForInput
                    )
                })
                .count() as u32;
            let dept_failed = tasks
                .iter()
                .filter(|t| t.status == TaskStatus::Failed)
                .count() as u32;
            let dept_completed = tasks
                .iter()
                .filter(|t| t.status == TaskStatus::Completed)
                .count() as u32;

            department_analytics.push(crate::application::dto::project::DepartmentAnalytics {
                department_id: dept.id.clone(),
                department_name: dept.name.clone(),
                total_tasks: dept_total,
                completed: dept_completed,
                failed: dept_failed,
                success_rate: if dept_total > 0 {
                    dept_completed as f64 / dept_total as f64
                } else {
                    0.0
                },
                avg_duration_sec: 0,
            });

            total_tasks += dept_total;
            active_tasks += dept_active;
            failed_tasks += dept_failed;
            completed_tasks += dept_completed;
            total_agents += agents.len() as u32;

            dept_data.push(DepartmentData {
                department: dept.clone(),
                agents,
                active_tasks: dept_active,
            });
        }

        let pending_proposals = self
            .proposal_store()
            .list_proposals(project_id)
            .await
            .unwrap_or_default()
            .iter()
            .filter(|p| {
                matches!(
                    p.status,
                    crate::domain::project::proposal::ProposalStatus::Pending
                )
            })
            .count() as u32;

        let success_rate = if total_tasks > 0 {
            completed_tasks as f64 / total_tasks as f64
        } else {
            0.0
        };

        Ok(DashboardData {
            project_id: project_id.to_string(),
            project_name: project.name,
            settings: project.settings,
            departments: dept_data,
            pending_proposals,
            active_tasks,
            total_tasks,
            failed_tasks,
            total_agents,
            working_agents: active_tasks.min(total_agents),
            success_rate,
            department_analytics,
        })
    }

    /// Gather autonomy metrics for a project.
    pub async fn get_autonomy_metrics(&self, project_id: &str) -> Result<serde_json::Value> {
        let project = self
            .project_store()
            .get_project(project_id)
            .await?
            .with_context(|| "project not found")?;

        let departments = self
            .department_store()
            .list_departments(project_id)
            .await?;
        let mut total_tasks: u64 = 0;
        let mut completed_tasks: u64 = 0;
        let mut failed_tasks: u64 = 0;
        let mut auto_executed: u64 = 0;

        for dept in &departments {
            let tasks = self
                .task_store()
                .list_tasks(project_id, &dept.id)
                .await
                .unwrap_or_default();
            for task in &tasks {
                total_tasks += 1;
                match task.status {
                    TaskStatus::Completed => completed_tasks += 1,
                    TaskStatus::Failed => failed_tasks += 1,
                    _ => {}
                }
                if let Some(cat) = &task.category {
                    if project
                        .settings
                        .auto_execution_policy
                        .allowed_categories
                        .contains(cat)
                    {
                        auto_executed += 1;
                    }
                }
            }
        }

        let success_rate = if total_tasks > 0 {
            completed_tasks as f64 / total_tasks as f64
        } else {
            0.0
        };

        let decisions = crate::infrastructure::autonomy_audit::read_decisions(
            &self.base_dir,
            project_id,
            1000,
        )
        .await
        .unwrap_or_default();

        let auto_approved_proposals = decisions
            .iter()
            .filter(|d| {
                matches!(
                    d.decision_type,
                    crate::infrastructure::autonomy_audit::AutonomyDecisionType::ProposalAutoApproval {
                        ..
                    }
                )
            })
            .count() as u64;

        Ok(serde_json::json!({
            "autonomy_level": project.settings.autonomy_level,
            "total_tasks": total_tasks,
            "completed_tasks": completed_tasks,
            "failed_tasks": failed_tasks,
            "auto_executed": auto_executed,
            "success_rate": success_rate,
            "auto_approved_proposals": auto_approved_proposals,
            "total_decisions": decisions.len(),
        }))
    }

    /// List execution timeline events for a task.
    pub async fn list_execution_history(
        &self,
        project_id: &str,
        dept_id: &str,
        task_id: &str,
    ) -> Result<Vec<crate::infrastructure::timeline_recorder::TimelineEvent>> {
        crate::infrastructure::timeline_recorder::read_timeline(
            &self.base_dir,
            project_id,
            dept_id,
            task_id,
            100,
        )
        .await
    }

    /// E-5: Auto-analyze performance patterns from episodes.
    /// Returns failure patterns grouped by (category, model).
    pub async fn auto_analyze_performance(
        &self,
        project_id: &str,
    ) -> Result<PerformanceAnalysis> {
        let ep_store = EpisodeStore::new(self.base_dir.clone());
        let episodes = ep_store
            .list_all_project_episodes(project_id)
            .await
            .unwrap_or_default();

        // Load agents to map agent_id → agent_type
        let departments = self
            .department_store()
            .list_departments(project_id)
            .await
            .unwrap_or_default();

        let mut agent_model_map: HashMap<String, String> = HashMap::new();
        for dept in &departments {
            let agents = self
                .agent_store()
                .list_agents(project_id, &dept.id)
                .await
                .unwrap_or_default();
            for agent in agents {
                let model = agent
                    .model_override
                    .clone()
                    .unwrap_or_else(|| agent.agent_type.to_string());
                agent_model_map.insert(agent.id.clone(), model);
            }
        }

        // Group episodes by (category, model)
        #[derive(Default)]
        struct Bucket {
            success: u32,
            failed: u32,
            errors: Vec<String>,
        }

        let mut buckets: HashMap<(String, String), Bucket> = HashMap::new();

        for ep in &episodes {
            let category = ep
                .task_category
                .clone()
                .unwrap_or_else(|| "uncategorized".to_string());
            let model = agent_model_map
                .get(&ep.agent_id)
                .cloned()
                .unwrap_or_else(|| "unknown".to_string());
            let key = (category, model);
            let bucket = buckets.entry(key).or_default();
            match &ep.outcome {
                EpisodeOutcome::Success { .. } => bucket.success += 1,
                EpisodeOutcome::Failed { reason } => {
                    bucket.failed += 1;
                    if bucket.errors.len() < 5 {
                        bucket.errors.push(reason.clone());
                    }
                }
            }
        }

        let mut weak_spots = Vec::new();
        let mut strong_spots = Vec::new();
        let mut recommendations = Vec::new();

        for ((category, model), bucket) in &buckets {
            let total = bucket.success + bucket.failed;
            if total == 0 {
                continue;
            }
            let success_rate = bucket.success as f64 / total as f64;

            if success_rate < 0.7 && total >= 5 {
                weak_spots.push(WeakSpot {
                    category: category.clone(),
                    model: model.clone(),
                    success_rate,
                    failure_count: bucket.failed,
                    common_errors: bucket.errors.clone(),
                });

                // Generate recommendations for weak spots
                if success_rate < 0.3 {
                    recommendations.push(EvolutionRecommendation {
                        recommendation_type: EvolutionRecommendationType::EscalationNeeded,
                        category: category.clone(),
                        description: format!(
                            "Category '{}' with model '{}' has critical failure rate ({:.0}%). Manual review needed.",
                            category, model, success_rate * 100.0
                        ),
                        confidence: 0.9,
                    });
                } else if success_rate < 0.5 {
                    recommendations.push(EvolutionRecommendation {
                        recommendation_type: EvolutionRecommendationType::ModelSwitch,
                        category: category.clone(),
                        description: format!(
                            "Consider switching model for '{}' tasks (current: '{}', success rate: {:.0}%).",
                            category, model, success_rate * 100.0
                        ),
                        confidence: 0.7,
                    });
                } else {
                    recommendations.push(EvolutionRecommendation {
                        recommendation_type: EvolutionRecommendationType::PromptImprovement,
                        category: category.clone(),
                        description: format!(
                            "Prompt tuning recommended for '{}' tasks with model '{}' ({:.0}% success).",
                            category, model, success_rate * 100.0
                        ),
                        confidence: 0.6,
                    });
                }
            } else if success_rate >= 0.9 && total >= 3 {
                strong_spots.push(StrongSpot {
                    category: category.clone(),
                    model: model.clone(),
                    success_rate,
                    task_count: total,
                });
            }
        }

        // Sort weak spots by success rate ascending (worst first)
        weak_spots.sort_by(|a, b| a.success_rate.partial_cmp(&b.success_rate).unwrap_or(std::cmp::Ordering::Equal));
        // Sort strong spots by success rate descending (best first)
        strong_spots.sort_by(|a, b| b.success_rate.partial_cmp(&a.success_rate).unwrap_or(std::cmp::Ordering::Equal));

        Ok(PerformanceAnalysis {
            project_id: project_id.to_string(),
            analyzed_at: Utc::now(),
            total_episodes: episodes.len() as u32,
            weak_spots,
            strong_spots,
            recommendations,
        })
    }
}
