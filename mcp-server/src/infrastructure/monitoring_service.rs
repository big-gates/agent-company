use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use chrono::Utc;
use serde::Serialize;
use tokio::sync::broadcast;
use tokio::time::timeout;

use crate::adapters::outbound::persistence::{
    agent_store::AgentStore, department_store::DepartmentStore, episode_store::EpisodeStore,
    opportunity_scan_store::OpportunityScanStore, project_store::ProjectStore,
    proposal_store::ProposalStore, shared_context_store::SharedContextStore, task_store::TaskStore,
};
use crate::application::ports::model_provider::ModelProvider;
use crate::application::usecases::comms::scanner;
use crate::application::usecases::cross_department::patrol_analyzer::PatrolResult;
use crate::application::usecases::development_opportunity::{
    CliEnrichmentResult, DepartmentOpportunityInput, OpportunityCandidate,
    OpportunityProjectSnapshot, OpportunityScanReport, build_cli_enrichment_prompt,
    candidate_to_proposal, collect_signal_feed, detect_opportunities, is_duplicate_candidate,
    parse_cli_enrichment_response, should_enrich_with_cli,
};
use crate::domain::project::entities::*;
use crate::domain::project::episode::EpisodeOutcome;
use crate::domain::project::proposal::{OpportunitySignal, Proposal, ProposalKind, ProposalOrigin};
use crate::domain::project::shared_context::*;
use crate::domain::project::task::*;
use crate::infrastructure::cli_provider::CliProvider;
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
    pub opportunity_scan_status: OpportunityScanStatus,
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

    fn opportunity_scan_store(&self) -> OpportunityScanStore {
        OpportunityScanStore::new(self.base_dir.clone())
    }

    fn task_store(&self) -> TaskStore {
        TaskStore::new(self.base_dir.clone())
    }

    fn context_store(&self) -> SharedContextStore {
        SharedContextStore::new(self.base_dir.clone())
    }

    pub fn health_checker(&self) -> &Arc<HealthChecker> {
        &self.health_checker
    }

    /// D-12: Auto anomaly detection after episode recording.
    pub async fn auto_detect_and_alert(&self, project_id: &str, dept_filter: Option<&str>) {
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

        match self
            .scan_opportunities_if_enabled(project_id, dept_filter)
            .await
        {
            Ok(Some(_)) | Ok(None) => {}
            Err(error) => {
                tracing::warn!(
                    error = %error,
                    project_id = %project_id,
                    dept_filter = dept_filter.unwrap_or("all"),
                    "opportunity scan failed after anomaly detection"
                );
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
        let opportunity_scan_status = self
            .opportunity_scan_store()
            .get_status(project_id)
            .await?
            .unwrap_or_else(|| OpportunityScanStatus::empty(project_id));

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
            opportunity_scan_status,
        })
    }

    /// Gather autonomy metrics for a project.
    pub async fn get_autonomy_metrics(&self, project_id: &str) -> Result<serde_json::Value> {
        let project = self
            .project_store()
            .get_project(project_id)
            .await?
            .with_context(|| "project not found")?;

        let departments = self.department_store().list_departments(project_id).await?;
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

        let decisions =
            crate::infrastructure::autonomy_audit::read_decisions(&self.base_dir, project_id, 1000)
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
    pub async fn auto_analyze_performance(&self, project_id: &str) -> Result<PerformanceAnalysis> {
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
        weak_spots.sort_by(|a, b| {
            a.success_rate
                .partial_cmp(&b.success_rate)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        // Sort strong spots by success rate descending (best first)
        strong_spots.sort_by(|a, b| {
            b.success_rate
                .partial_cmp(&a.success_rate)
                .unwrap_or(std::cmp::Ordering::Equal)
        });

        Ok(PerformanceAnalysis {
            project_id: project_id.to_string(),
            analyzed_at: Utc::now(),
            total_episodes: episodes.len() as u32,
            weak_spots,
            strong_spots,
            recommendations,
        })
    }

    /// Run patrol analysis on a department, generate improvement proposals,
    /// save them, and broadcast results via WebSocket.
    pub async fn run_patrol(&self, project_id: &str, dept_id: &str) -> Result<PatrolResult> {
        let report = self.scan_opportunities(project_id, Some(dept_id)).await?;

        Ok(PatrolResult {
            suggestions_count: report.candidates_detected,
            proposals_created: report.proposals_created,
        })
    }

    pub async fn scan_opportunities(
        &self,
        project_id: &str,
        dept_filter: Option<&str>,
    ) -> Result<OpportunityScanReport> {
        let project = self
            .project_store()
            .get_project(project_id)
            .await?
            .with_context(|| format!("project not found: {project_id}"))?;
        let snapshot = self
            .build_opportunity_snapshot(project_id, dept_filter, &project.settings.opportunity_scan)
            .await?;
        let candidates = detect_opportunities(&snapshot);
        let signals = collect_signal_feed(&candidates);

        let dept_lookup: HashMap<String, DepartmentOpportunityInput> = snapshot
            .departments
            .iter()
            .cloned()
            .map(|dept| (dept.department.id.clone(), dept))
            .collect();

        let mut existing_proposals = snapshot.existing_proposals.clone();
        let proposal_store = self.proposal_store();
        let mut created = Vec::new();

        for candidate in &candidates {
            if is_duplicate_candidate(candidate, &existing_proposals) {
                continue;
            }

            let source_agent_id = self
                .resolve_opportunity_agent(project_id, candidate, &dept_lookup)
                .await;
            let cli_result = self
                .maybe_enrich_candidate(&project, candidate, &dept_lookup)
                .await;
            let proposal = candidate_to_proposal(candidate, &source_agent_id, cli_result.as_ref());

            proposal_store.save_proposal(&proposal).await?;
            existing_proposals.push(proposal.clone());
            self.broadcast_opportunity(&proposal, candidate).await;
            created.push(proposal);
        }

        let scan_status = OpportunityScanStatus {
            project_id: project_id.to_string(),
            last_scanned_at: Some(Utc::now()),
            last_scan_candidates: candidates.len(),
            last_scan_created: created.len(),
        };
        self.opportunity_scan_store()
            .save_status(&scan_status)
            .await?;

        Ok(OpportunityScanReport {
            candidates_detected: candidates.len(),
            proposals_created: created.len(),
            opportunities: created,
            signals,
            scan_status,
        })
    }

    pub async fn scan_opportunities_if_enabled(
        &self,
        project_id: &str,
        dept_filter: Option<&str>,
    ) -> Result<Option<OpportunityScanReport>> {
        let project = self
            .project_store()
            .get_project(project_id)
            .await?
            .with_context(|| format!("project not found: {project_id}"))?;

        if !project.settings.opportunity_scan.enabled {
            return Ok(None);
        }

        self.scan_opportunities(project_id, dept_filter)
            .await
            .map(Some)
    }

    pub async fn list_opportunities(&self, project_id: &str) -> Result<Vec<Proposal>> {
        let mut proposals = self.proposal_store().list_proposals(project_id).await?;
        proposals.retain(|proposal| {
            !proposal.source_signals.is_empty()
                || proposal.proposal_kind == ProposalKind::Epic
                || proposal.origin != ProposalOrigin::Manual
        });
        proposals.sort_by(|left, right| right.created_at.cmp(&left.created_at));
        Ok(proposals)
    }

    pub async fn list_opportunity_signals(
        &self,
        project_id: &str,
        dept_filter: Option<&str>,
    ) -> Result<Vec<OpportunitySignal>> {
        let project = self
            .project_store()
            .get_project(project_id)
            .await?
            .with_context(|| format!("project not found: {project_id}"))?;
        let snapshot = self
            .build_opportunity_snapshot(project_id, dept_filter, &project.settings.opportunity_scan)
            .await?;
        let candidates = detect_opportunities(&snapshot);
        Ok(collect_signal_feed(&candidates))
    }

    /// List all shared contexts for a project.
    pub async fn list_shared_contexts(&self, project_id: &str) -> Result<Vec<SharedContext>> {
        self.context_store().list_contexts(project_id).await
    }

    /// List communication messages for a department (outgoing from outbox + incoming from received/).
    pub async fn list_department_comms(
        &self,
        project_id: &str,
        dept_id: &str,
    ) -> Result<Vec<crate::application::dto::project::CommsMessageDto>> {
        use crate::application::dto::project::CommsMessageDto;

        let dept_store = self.department_store();
        let dept = dept_store
            .get_department(project_id, dept_id)
            .await?
            .with_context(|| format!("department not found: {dept_id}"))?;

        let mut messages = Vec::new();

        // Outgoing messages
        let outgoing = scanner::scan_department_outbox(&std::path::PathBuf::from(&dept.workdir))
            .await
            .unwrap_or_default();
        for msg in outgoing {
            messages.push(CommsMessageDto {
                id: msg
                    .file_path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string(),
                message_type: match msg.message_type {
                    scanner::CommsType::Share => "share".to_string(),
                    scanner::CommsType::Propose => "propose".to_string(),
                    scanner::CommsType::Suggest => "suggest".to_string(),
                },
                direction: "outgoing".to_string(),
                targets: msg.targets,
                impact: match msg.impact {
                    scanner::CommsImpact::Low => "low".to_string(),
                    scanner::CommsImpact::Medium => "medium".to_string(),
                    scanner::CommsImpact::High => "high".to_string(),
                },
                title: msg.title,
                content: msg.content,
                source_department: dept.name.clone(),
            });
        }

        // Incoming messages (received/ directory)
        let received_dir = std::path::PathBuf::from(&dept.workdir).join("received");
        if received_dir.is_dir() {
            if let Ok(mut entries) = tokio::fs::read_dir(&received_dir).await {
                while let Ok(Some(entry)) = entries.next_entry().await {
                    let path = entry.path();
                    if path.extension().and_then(|e| e.to_str()) != Some("md") {
                        continue;
                    }
                    // Try to parse as comms message
                    let raw = match tokio::fs::read_to_string(&path).await {
                        Ok(r) => r,
                        Err(_) => continue,
                    };
                    let filename = path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string();
                    // Simple parse: use filename as id, content as-is
                    messages.push(CommsMessageDto {
                        id: filename,
                        message_type: "share".to_string(),
                        direction: "incoming".to_string(),
                        targets: vec![],
                        impact: "medium".to_string(),
                        title: raw
                            .lines()
                            .find(|l| !l.trim().is_empty())
                            .unwrap_or("(untitled)")
                            .trim()
                            .to_string(),
                        content: raw,
                        source_department: "unknown".to_string(),
                    });
                }
            }
        }

        Ok(messages)
    }

    async fn build_opportunity_snapshot(
        &self,
        project_id: &str,
        dept_filter: Option<&str>,
        scan_config: &OpportunityScanConfig,
    ) -> Result<OpportunityProjectSnapshot> {
        let all_contexts = self.context_store().list_contexts(project_id).await?;
        let all_insights = EpisodeStore::new(self.base_dir.clone())
            .list_insights(project_id)
            .await
            .unwrap_or_default();
        let existing_proposals = self.proposal_store().list_proposals(project_id).await?;
        let departments = self
            .department_store()
            .list_departments(project_id)
            .await?
            .into_iter()
            .filter(|dept| dept_filter.is_none_or(|filter| filter == dept.id))
            .collect::<Vec<_>>();

        let mut dept_inputs = Vec::new();
        for dept in departments {
            let tasks = if scan_config.include_runtime_events {
                self.task_store().list_tasks(project_id, &dept.id).await?
            } else {
                Vec::new()
            };
            let agents = self.agent_store().list_agents(project_id, &dept.id).await?;
            let pending_contexts = if scan_config.include_shared_contexts {
                all_contexts
                    .iter()
                    .filter(|context| {
                        context.source_department_id != dept.id
                            && !context.consumed_by.contains(&dept.id)
                    })
                    .cloned()
                    .collect::<Vec<_>>()
            } else {
                Vec::new()
            };
            let learning_insights = if scan_config.include_learning_insights {
                all_insights
                    .iter()
                    .filter(|insight| insight.department_id == dept.id)
                    .take(5)
                    .cloned()
                    .collect::<Vec<_>>()
            } else {
                Vec::new()
            };

            dept_inputs.push(DepartmentOpportunityInput {
                department: dept,
                tasks,
                pending_contexts,
                learning_insights,
                active_agents: agents.iter().filter(|agent| agent.is_active).count(),
            });
        }

        Ok(OpportunityProjectSnapshot {
            project_id: project_id.to_string(),
            departments: dept_inputs,
            existing_proposals,
        })
    }

    async fn resolve_opportunity_agent(
        &self,
        project_id: &str,
        candidate: &OpportunityCandidate,
        dept_lookup: &HashMap<String, DepartmentOpportunityInput>,
    ) -> String {
        let preferred_dept_id = if candidate.source_department_id == "system" {
            candidate.target_department_ids.first().cloned()
        } else {
            Some(candidate.source_department_id.clone())
        };

        let dept_id = preferred_dept_id
            .filter(|dept_id| dept_lookup.contains_key(dept_id))
            .unwrap_or_else(|| {
                candidate
                    .target_department_ids
                    .first()
                    .cloned()
                    .unwrap_or_default()
            });

        if dept_id.is_empty() {
            return "system".to_string();
        }

        self.agent_store()
            .list_agents(project_id, &dept_id)
            .await
            .ok()
            .and_then(|agents| agents.into_iter().find(|agent| agent.is_active))
            .map(|agent| agent.id)
            .unwrap_or_else(|| "system".to_string())
    }

    async fn maybe_enrich_candidate(
        &self,
        project: &Project,
        candidate: &OpportunityCandidate,
        dept_lookup: &HashMap<String, DepartmentOpportunityInput>,
    ) -> Option<CliEnrichmentResult> {
        if !project.settings.orchestrator.enabled || !should_enrich_with_cli(candidate) {
            return None;
        }

        let binary = project.settings.orchestrator.agent_type.to_string();
        let workdir = self.resolve_candidate_workdir(candidate, dept_lookup);
        let provider = CliProvider::new(binary, workdir);
        let (system_prompt, prompt) = build_cli_enrichment_prompt(candidate);
        let model_id = project.settings.orchestrator.model_override.as_deref();

        let result = timeout(
            Duration::from_secs(20),
            provider.execute(&prompt, &system_prompt, model_id),
        )
        .await
        .ok()?
        .ok()?;

        parse_cli_enrichment_response(&result)
    }

    fn resolve_candidate_workdir(
        &self,
        candidate: &OpportunityCandidate,
        dept_lookup: &HashMap<String, DepartmentOpportunityInput>,
    ) -> String {
        candidate
            .target_department_ids
            .iter()
            .chain(std::iter::once(&candidate.source_department_id))
            .find_map(|dept_id| {
                dept_lookup
                    .get(dept_id)
                    .map(|dept| dept.department.workdir.to_string_lossy().to_string())
            })
            .unwrap_or_else(|| ".".to_string())
    }

    async fn broadcast_opportunity(&self, proposal: &Proposal, candidate: &OpportunityCandidate) {
        let detected_msg = serde_json::json!({
            "type": "opportunity:detected",
            "proposal": proposal,
            "signals": candidate.source_signals,
        });
        let _ = self.ws_tx.send(detected_msg.to_string());

        let proposal_msg = serde_json::json!({
            "type": "proposal:created",
            "proposal": proposal,
        });
        let _ = self.ws_tx.send(proposal_msg.to_string());
    }

    /// List recent completed/failed/cancelled tasks across all departments.
    pub async fn list_project_execution_history(
        &self,
        project_id: &str,
        limit: usize,
    ) -> Result<Vec<crate::application::dto::project::EnrichedTaskDto>> {
        use crate::application::dto::project::EnrichedTaskDto;

        let dept_store = self.department_store();
        let agent_store = self.agent_store();
        let task_store = self.task_store();

        let departments = dept_store.list_departments(project_id).await?;

        // Build name lookups
        let mut dept_map: HashMap<String, String> = HashMap::new();
        let mut agent_map: HashMap<String, String> = HashMap::new();
        for dept in &departments {
            dept_map.insert(dept.id.clone(), dept.name.clone());
            let agents = agent_store
                .list_agents(project_id, &dept.id)
                .await
                .unwrap_or_default();
            for agent in agents {
                agent_map.insert(agent.id.clone(), agent.name.clone());
            }
        }

        // Collect terminal-state tasks
        let mut history: Vec<EnrichedTaskDto> = Vec::new();
        for dept in &departments {
            let tasks = task_store
                .list_tasks(project_id, &dept.id)
                .await
                .unwrap_or_default();
            for task in tasks {
                if matches!(
                    task.status,
                    TaskStatus::Completed | TaskStatus::Failed | TaskStatus::Cancelled
                ) {
                    let department_name = dept_map
                        .get(&task.department_id)
                        .cloned()
                        .unwrap_or_else(|| "Unknown".to_string());
                    let agent_name = agent_map
                        .get(&task.assigned_agent_id)
                        .cloned()
                        .unwrap_or_else(|| "Unknown".to_string());
                    history.push(EnrichedTaskDto {
                        task,
                        department_name,
                        agent_name,
                    });
                }
            }
        }

        // Sort by completed_at descending (most recent first)
        history.sort_by(|a, b| {
            let a_time = a.task.completed_at.as_ref();
            let b_time = b.task.completed_at.as_ref();
            b_time.cmp(&a_time)
        });

        // Limit
        history.truncate(limit);

        Ok(history)
    }
}
