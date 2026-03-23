use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use chrono::Utc;
use serde::Serialize;
use tokio::sync::{Mutex, Notify, broadcast};
use uuid::Uuid;

use crate::adapters::outbound::persistence::{
    agent_store::AgentStore, department_store::DepartmentStore, project_store::ProjectStore,
    proposal_store::ProposalStore, shared_context_store::SharedContextStore, task_store::TaskStore,
};
use crate::application::ports::tool_provider_registry::ToolProviderRegistry;
use crate::application::usecases::comms::router;
use crate::application::usecases::cross_department::{
    event_bus::ProjectEventBus, patrol_analyzer::PatrolResult,
};
use crate::application::usecases::development_opportunity::OpportunityScanReport;
use crate::application::usecases::task_execution::scheduler::TaskScheduler;
use crate::domain::project::entities::*;
use crate::domain::project::proposal::{OpportunitySignal, Proposal};
use crate::domain::project::shared_context::*;
use crate::domain::project::suggestion::{Suggestion, SuggestionImpact, SuggestionStats};
use crate::domain::project::task::*;
use crate::infrastructure::background_analyzer::BackgroundAnalyzer;
use crate::infrastructure::cost_tracker::CostTracker;
use crate::infrastructure::health_checker::HealthChecker;
use crate::infrastructure::integration_service::IntegrationService;
use crate::infrastructure::learning_service::LearningService;
use crate::infrastructure::migration;
use crate::infrastructure::monitoring_service::MonitoringService;
use crate::infrastructure::orchestrator_service::OrchestratorService;
use crate::infrastructure::proposal_service::ProposalService;
use crate::infrastructure::suggestion_service::SuggestionService;
use crate::infrastructure::task_execution_service::TaskExecutionService;

// Re-export orchestrator types from orchestrator_service
pub use crate::infrastructure::orchestrator_service::{OrchestratorResult, OrchestratorTaskPlan};

#[derive(Debug, Clone, Serialize)]
pub struct DepartmentLoopStatus {
    pub department_id: String,
    pub status: String, // "running" | "paused"
}

/// Extract JSON object from a string that may contain markdown code fences
/// or other surrounding text.
fn extract_json_from_response(text: &str) -> Option<String> {
    let trimmed = text.trim();

    // Try direct parse first
    if trimmed.starts_with('{') {
        if let Some(end) = find_matching_brace(trimmed) {
            return Some(trimmed[..=end].to_string());
        }
    }

    // Try extracting from markdown code fence
    if let Some(start) = trimmed.find("```json") {
        let after = &trimmed[start + 7..];
        if let Some(end) = after.find("```") {
            let json_str = after[..end].trim();
            return Some(json_str.to_string());
        }
    }
    if let Some(start) = trimmed.find("```") {
        let after = &trimmed[start + 3..];
        // Skip optional language tag on the same line
        let after = if let Some(nl) = after.find('\n') {
            &after[nl + 1..]
        } else {
            after
        };
        if let Some(end) = after.find("```") {
            let json_str = after[..end].trim();
            if json_str.starts_with('{') {
                return Some(json_str.to_string());
            }
        }
    }

    // Last resort: find first { and last }
    let first_brace = trimmed.find('{')?;
    let last_brace = trimmed.rfind('}')?;
    if first_brace < last_brace {
        Some(trimmed[first_brace..=last_brace].to_string())
    } else {
        None
    }
}

/// Find the index of the matching closing brace for an opening brace at index 0.
fn find_matching_brace(s: &str) -> Option<usize> {
    let mut depth = 0i32;
    let mut in_string = false;
    let mut escape_next = false;
    for (i, ch) in s.char_indices() {
        if escape_next {
            escape_next = false;
            continue;
        }
        if ch == '\\' && in_string {
            escape_next = true;
            continue;
        }
        if ch == '"' {
            in_string = !in_string;
            continue;
        }
        if in_string {
            continue;
        }
        if ch == '{' {
            depth += 1;
        } else if ch == '}' {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
    }
    None
}

// Re-export dashboard types from monitoring_service for backwards compatibility
pub use crate::infrastructure::monitoring_service::DashboardData;

// ---------------------------------------------------------------------------
// ProjectService
// ---------------------------------------------------------------------------

/// The main orchestration service that ties together stores, the event bus,
/// the task scheduler, and proposal generation for the multi-project system.
pub struct ProjectService {
    base_dir: PathBuf,
    event_bus: ProjectEventBus,
    scheduler: TaskScheduler,
    learning: LearningService,
    cost_tracker: CostTracker,
    /// Channel for broadcasting events to WebSocket clients.
    ws_tx: broadcast::Sender<String>,
    /// Tracks which departments have active execution loops.
    active_loops: Arc<Mutex<HashSet<String>>>,
    /// Tracks which department loops are paused.
    paused_loops: Arc<Mutex<HashSet<String>>>,
    /// Tracks which projects have active opportunity scan loops.
    active_opportunity_scan_loops: Arc<Mutex<HashSet<String>>>,
    /// Tracks cancel signals for running tasks.
    cancel_signals: Arc<Mutex<HashMap<String, Arc<Notify>>>>,
    /// Tracks processed GitHub issue numbers per project (to avoid duplicates).
    github_processed: Arc<Mutex<HashMap<String, HashSet<u64>>>>,
    /// Provider health checker for endpoint monitoring and failover.
    health_checker: Arc<HealthChecker>,
    /// Sub-service: orchestration (chat→task decomposition, AI routing)
    orchestrator: OrchestratorService,
    /// Sub-service: task execution (retry, workflows)
    task_exec: TaskExecutionService,
    /// Sub-service: monitoring (anomaly detection, dashboard, metrics)
    monitoring: Arc<MonitoringService>,
    /// Sub-service: proposal approval/rejection
    proposal_svc: ProposalService,
    /// Sub-service: external integrations (GitHub, etc.)
    integration_svc: Arc<IntegrationService>,
    /// F-1: Central tool provider registry for domain-specific tool execution.
    tool_registry: Arc<ToolProviderRegistry>,
    /// G-2: Autonomous suggestion service.
    suggestion_svc: SuggestionService,
}

pub fn infer_task_category(title: &str, description: &str) -> Option<String> {
    let text = format!("{} {}", title, description).to_ascii_lowercase();
    let categories = [
        (
            "bug",
            &["bug", "fix", "error", "crash", "broken", "issue"][..],
        ),
        ("feature", &["feature", "add", "implement", "create", "new"]),
        (
            "refactor",
            &["refactor", "cleanup", "reorganize", "restructure"],
        ),
        ("test", &["test", "spec", "coverage", "assert"]),
        ("docs", &["document", "readme", "doc", "guide", "comment"]),
        (
            "devops",
            &["deploy", "ci", "cd", "pipeline", "docker", "kubernetes"],
        ),
        (
            "security",
            &[
                "security",
                "auth",
                "permission",
                "vulnerability",
                "xss",
                "sql injection",
            ],
        ),
        (
            "performance",
            &["performance", "optimize", "speed", "cache", "slow"],
        ),
        (
            "ui",
            &["ui", "ux", "design", "layout", "style", "css", "component"],
        ),
        ("api", &["api", "endpoint", "rest", "graphql", "webhook"]),
        // E-4: Finance domain categories
        (
            "finance",
            &[
                "budget",
                "accounting",
                "invoice",
                "revenue",
                "expense",
                "audit",
                "financial",
                "balance sheet",
            ],
        ),
        (
            "legal",
            &[
                "contract",
                "compliance",
                "regulation",
                "legal",
                "policy",
                "terms",
            ],
        ),
    ];
    for (cat, keywords) in &categories {
        if keywords.iter().any(|kw| text.contains(kw)) {
            return Some(cat.to_string());
        }
    }
    None
}

impl ProjectService {
    pub fn new(base_dir: PathBuf, tool_registry: Arc<ToolProviderRegistry>) -> Self {
        let (ws_tx, _) = broadcast::channel(512);
        let learning = LearningService::new(base_dir.clone());
        let cost_tracker = CostTracker::new(base_dir.clone());
        let health_checker = Arc::new(HealthChecker::new());
        health_checker.start_background_loop();

        let orchestrator = OrchestratorService::new(base_dir.clone());
        let task_exec = TaskExecutionService::new(base_dir.clone());
        let proposal_svc = ProposalService::new(base_dir.clone());
        let github_processed: Arc<Mutex<HashMap<String, HashSet<u64>>>> =
            Arc::new(Mutex::new(HashMap::new()));
        let integration_svc = Arc::new(IntegrationService::new(
            base_dir.clone(),
            Arc::clone(&github_processed),
        ));
        let monitoring = Arc::new(MonitoringService::new(
            base_dir.clone(),
            ws_tx.clone(),
            Arc::clone(&health_checker),
            CostTracker::new(base_dir.clone()),
        ));

        let suggestion_svc = SuggestionService::new(
            base_dir.clone(),
            ws_tx.clone(),
            Some(Arc::clone(&monitoring)),
        );

        // G-2: Start background analyzer loop
        let bg_analyzer = Arc::new(BackgroundAnalyzer::new(
            base_dir.clone(),
            SuggestionService::new(base_dir.clone(), ws_tx.clone(), None),
        ));
        bg_analyzer.start_background_loop();

        Self {
            base_dir,
            event_bus: ProjectEventBus::new(),
            scheduler: TaskScheduler::new(),
            learning,
            cost_tracker,
            ws_tx,
            active_loops: Arc::new(Mutex::new(HashSet::new())),
            paused_loops: Arc::new(Mutex::new(HashSet::new())),
            active_opportunity_scan_loops: Arc::new(Mutex::new(HashSet::new())),
            cancel_signals: Arc::new(Mutex::new(HashMap::new())),
            github_processed,
            health_checker,
            orchestrator,
            task_exec,
            monitoring,
            proposal_svc,
            integration_svc,
            tool_registry,
            suggestion_svc,
        }
    }

    pub fn tool_registry(&self) -> &Arc<ToolProviderRegistry> {
        &self.tool_registry
    }

    pub fn ws_sender(&self) -> broadcast::Sender<String> {
        self.ws_tx.clone()
    }

    pub fn base_dir(&self) -> &PathBuf {
        &self.base_dir
    }

    pub fn cost_tracker(&self) -> &CostTracker {
        &self.cost_tracker
    }

    pub fn scheduler(&self) -> &TaskScheduler {
        &self.scheduler
    }

    pub fn learning(&self) -> &LearningService {
        &self.learning
    }

    pub fn health_checker(&self) -> &Arc<HealthChecker> {
        &self.health_checker
    }

    pub fn orchestrator(&self) -> &OrchestratorService {
        &self.orchestrator
    }

    pub fn task_exec(&self) -> &TaskExecutionService {
        &self.task_exec
    }

    pub fn monitoring(&self) -> &Arc<MonitoringService> {
        &self.monitoring
    }

    // -- G-2: Suggestion delegation methods --

    pub async fn list_pending_suggestions(&self, project_id: &str) -> Result<Vec<Suggestion>> {
        self.suggestion_svc.list_pending(project_id).await
    }

    pub async fn list_suggestion_history(&self, project_id: &str) -> Result<Vec<Suggestion>> {
        self.suggestion_svc.list_history(project_id).await
    }

    pub async fn accept_suggestion(
        &self,
        project_id: &str,
        suggestion_id: &str,
    ) -> Result<Suggestion> {
        self.suggestion_svc
            .accept_suggestion(project_id, suggestion_id)
            .await
    }

    pub async fn dismiss_suggestion(
        &self,
        project_id: &str,
        suggestion_id: &str,
        reason: Option<String>,
    ) -> Result<Suggestion> {
        self.suggestion_svc
            .dismiss_suggestion(project_id, suggestion_id, reason)
            .await
    }

    pub async fn list_suggestion_impacts(&self, project_id: &str) -> Vec<SuggestionImpact> {
        self.suggestion_svc.list_impacts(project_id).await
    }

    pub async fn suggestion_stats(&self, project_id: &str) -> Result<SuggestionStats> {
        self.suggestion_svc.compute_stats(project_id).await
    }

    /// Check whether any department execution loop is running for a project.
    pub async fn is_project_running(&self, project_id: &str) -> bool {
        let active = self.active_loops.lock().await;
        let prefix = format!("{project_id}:");
        active.iter().any(|key| key.starts_with(&prefix))
    }

    /// Pause a department's execution loop
    pub async fn pause_department_loop(&self, project_id: &str, dept_id: &str) {
        let loop_key = format!("{project_id}:{dept_id}");
        self.paused_loops.lock().await.insert(loop_key);
        let ws_msg = serde_json::json!({
            "type": "department:paused",
            "projectId": project_id,
            "departmentId": dept_id,
        });
        let _ = self.ws_tx.send(ws_msg.to_string());
        tracing::info!(project_id = %project_id, dept_id = %dept_id, "department loop paused");
    }

    /// Resume a department's execution loop
    pub async fn resume_department_loop(&self, project_id: &str, dept_id: &str) {
        let loop_key = format!("{project_id}:{dept_id}");
        self.paused_loops.lock().await.remove(&loop_key);
        let ws_msg = serde_json::json!({
            "type": "department:resumed",
            "projectId": project_id,
            "departmentId": dept_id,
        });
        let _ = self.ws_tx.send(ws_msg.to_string());
        tracing::info!(project_id = %project_id, dept_id = %dept_id, "department loop resumed");
    }

    /// Check if a department's loop is paused
    pub async fn is_department_paused(&self, project_id: &str, dept_id: &str) -> bool {
        let loop_key = format!("{project_id}:{dept_id}");
        self.paused_loops.lock().await.contains(&loop_key)
    }

    /// Cancel a running task by task ID.
    pub async fn cancel_task(&self, project_id: &str, dept_id: &str, task_id: &str) -> Result<()> {
        // 1. Check if cancel signal exists (task is running)
        let signal = {
            let signals = self.cancel_signals.lock().await;
            signals.get(task_id).cloned()
        };

        if let Some(signal) = signal {
            // 2. Notify the executor to cancel
            signal.notify_waiters();

            // 3. Update task status
            let task_store = self.task_store();
            if let Some(mut task) = task_store.get_task(project_id, dept_id, task_id).await? {
                task.status = TaskStatus::Cancelled;
                task.completed_at = Some(chrono::Utc::now());
                task_store.save_task(&task).await?;
            }

            // 4. Remove signal
            self.cancel_signals.lock().await.remove(task_id);

            // 5. Broadcast WS event
            let ws_msg = serde_json::json!({
                "type": "task:cancelled",
                "projectId": project_id,
                "departmentId": dept_id,
                "taskId": task_id,
            });
            let _ = self.ws_tx.send(ws_msg.to_string());

            tracing::info!(
                project_id = %project_id,
                dept_id = %dept_id,
                task_id = %task_id,
                "task cancelled by user"
            );
            Ok(())
        } else {
            // Task is not running — handle Queued and WaitingForInput cancellation
            let task_store = self.task_store();
            if let Some(mut task) = task_store.get_task(project_id, dept_id, task_id).await? {
                if task.status == TaskStatus::WaitingForInput || task.status == TaskStatus::Queued {
                    task.status = TaskStatus::Cancelled;
                    task.completed_at = Some(chrono::Utc::now());
                    task_store.save_task(&task).await?;

                    let ws_msg = serde_json::json!({
                        "type": "task:cancelled",
                        "projectId": project_id,
                        "departmentId": dept_id,
                        "taskId": task_id,
                    });
                    let _ = self.ws_tx.send(ws_msg.to_string());

                    tracing::info!(
                        task_id = %task_id,
                        status = ?task.status,
                        "non-running task cancelled"
                    );
                    return Ok(());
                }
            }
            bail!("task {} is not currently running or cancellable", task_id)
        }
    }

    /// Respond to a task that is waiting for user input.
    pub async fn respond_to_task(
        &self,
        project_id: &str,
        dept_id: &str,
        task_id: &str,
        response: &str,
    ) -> Result<Task> {
        let task_store = self.task_store();
        let mut task = task_store
            .get_task(project_id, dept_id, task_id)
            .await?
            .with_context(|| format!("task not found: {task_id}"))?;

        if task.status != TaskStatus::WaitingForInput {
            bail!(
                "task {} is not waiting for input (current status: {:?})",
                task_id,
                task.status
            );
        }

        // Record user response on the last interaction
        let question_text = task
            .interactions
            .last()
            .map(|i| i.question.clone())
            .unwrap_or_default();
        if let Some(last) = task.interactions.last_mut() {
            last.response = Some(response.to_string());
            last.responded_at = Some(Utc::now());
        }

        // Record autonomy audit for manual answer
        {
            let project = self
                .project_store()
                .get_project(project_id)
                .await
                .ok()
                .flatten();
            let autonomy = project
                .as_ref()
                .map(|p| p.settings.autonomy_level)
                .unwrap_or(0);
            let audit_decision = crate::infrastructure::autonomy_audit::AutonomyDecision {
                id: Uuid::new_v4().to_string(),
                project_id: project_id.to_string(),
                timestamp: Utc::now(),
                decision_type: crate::infrastructure::autonomy_audit::AutonomyDecisionType::QuestionManuallyAnswered {
                    task_id: task_id.to_string(),
                    department_id: dept_id.to_string(),
                    question: question_text,
                    response: response.to_string(),
                },
                autonomy_level: autonomy,
                outcome: crate::infrastructure::autonomy_audit::AutonomyOutcome::Success,
            };
            if let Err(e) = crate::infrastructure::autonomy_audit::record_decision(
                &self.base_dir,
                project_id,
                &audit_decision,
            )
            .await
            {
                tracing::warn!(error = %e, "Failed to record autonomy audit for manual answer");
            }
        }

        task.continuation_count += 1;

        // Check if we've exceeded max interactions
        if !task.can_ask_question() {
            task.status = TaskStatus::Failed;
            task.completed_at = Some(Utc::now());
            task_store.save_task(&task).await?;

            let ws_failed = serde_json::json!({
                "type": "task:failed",
                "projectId": project_id,
                "departmentId": dept_id,
                "taskId": task_id,
                "agentId": task.assigned_agent_id,
                "error": "Maximum interaction count exceeded",
            });
            let _ = self.ws_tx.send(ws_failed.to_string());
            bail!("task {} exceeded maximum interaction count", task_id);
        }

        // Re-queue the task
        task.status = TaskStatus::Queued;
        task.started_at = None;
        task_store.save_task(&task).await?;

        self.scheduler
            .enqueue(dept_id, task_id, task.priority.clone(), task.created_at)
            .await;

        // Broadcast task:resumed
        let ws_resumed = serde_json::json!({
            "type": "task:resumed",
            "projectId": project_id,
            "departmentId": dept_id,
            "taskId": task_id,
            "continuationCount": task.continuation_count,
        });
        let _ = self.ws_tx.send(ws_resumed.to_string());

        tracing::info!(
            task_id = %task_id,
            continuation_count = task.continuation_count,
            "task resumed after user response"
        );

        Ok(task)
    }

    /// Get loop statuses for all departments in a project
    pub async fn get_loop_statuses(&self, project_id: &str) -> Vec<DepartmentLoopStatus> {
        let active = self.active_loops.lock().await;
        let paused = self.paused_loops.lock().await;
        let prefix = format!("{project_id}:");
        let mut statuses = Vec::new();
        for key in active.iter() {
            if let Some(dept_id) = key.strip_prefix(&prefix) {
                let status = if paused.contains(key) {
                    "paused".to_string()
                } else {
                    "running".to_string()
                };
                statuses.push(DepartmentLoopStatus {
                    department_id: dept_id.to_string(),
                    status,
                });
            }
        }
        statuses
    }

    /// List communication messages for a department.
    pub async fn list_department_comms(
        &self,
        project_id: &str,
        dept_id: &str,
    ) -> Result<Vec<crate::application::dto::project::CommsMessageDto>> {
        self.monitoring
            .list_department_comms(project_id, dept_id)
            .await
    }

    /// List recent completed/failed/cancelled tasks across all departments.
    pub async fn list_execution_history(
        &self,
        project_id: &str,
        limit: usize,
    ) -> Result<Vec<crate::application::dto::project::EnrichedTaskDto>> {
        self.monitoring
            .list_project_execution_history(project_id, limit)
            .await
    }

    // -- Migration ----------------------------------------------------------

    /// Run legacy data migration if needed.
    pub async fn run_migration(&self) -> Result<Option<migration::MigrationResult>> {
        migration::migrate_legacy_data(&self.base_dir).await
    }

    /// Check migration status.
    pub async fn migration_status(&self) -> migration::MigrationStatus {
        migration::check_migration_status(&self.base_dir).await
    }

    // -- Department execution loop ------------------------------------------

    /// Start a background execution loop for a department.
    /// The loop polls for queued tasks every `interval` and executes them.
    /// Returns immediately if a loop is already running for this department.
    pub async fn start_department_loop(
        self: &Arc<Self>,
        project_id: String,
        dept_id: String,
        interval: Duration,
    ) {
        let loop_key = format!("{project_id}:{dept_id}");

        {
            let mut active = self.active_loops.lock().await;
            if active.contains(&loop_key) {
                tracing::debug!(dept_id = %dept_id, "execution loop already running");
                return;
            }
            active.insert(loop_key.clone());
        }

        let service = Arc::clone(self);
        let active_loops = Arc::clone(&self.active_loops);

        tokio::spawn(async move {
            tracing::info!(
                project_id = %project_id,
                dept_id = %dept_id,
                interval_sec = interval.as_secs(),
                "department execution loop started"
            );

            // Check immediately on start, then poll at interval
            let mut first_tick = true;
            loop {
                if first_tick {
                    first_tick = false;
                } else {
                    tokio::time::sleep(interval).await;
                }

                // Check if paused
                if service.paused_loops.lock().await.contains(&loop_key) {
                    continue;
                }

                // Check if department still exists
                let dept_store = DepartmentStore::new(service.base_dir.clone());
                let _dept = match dept_store.get_department(&project_id, &dept_id).await {
                    Ok(Some(d)) => d,
                    _ => {
                        tracing::info!(dept_id = %dept_id, "department removed, stopping loop");
                        break;
                    }
                };

                // Check queue length
                let queue_len = service.scheduler.get_queue_length(&dept_id).await;
                if queue_len == 0 {
                    continue;
                }

                // Execute next task (WS events are broadcast inside execute_next_task)
                match service.execute_next_task(&project_id, &dept_id).await {
                    Ok(Some(_result)) => {}
                    Ok(None) => {}
                    Err(e) => {
                        tracing::error!(
                            dept_id = %dept_id,
                            error = %e,
                            "department loop task execution failed"
                        );
                    }
                }
            }

            active_loops.lock().await.remove(&loop_key);
            tracing::info!(dept_id = %dept_id, "department execution loop stopped");
        });
    }

    /// Start execution loops for all departments in a project.
    /// Also re-hydrates the in-memory scheduler queue from persisted
    /// tasks that still have `Queued` status.
    pub async fn start_all_department_loops(
        self: &Arc<Self>,
        project_id: &str,
        interval: Duration,
    ) {
        let depts = self
            .department_store()
            .list_departments(project_id)
            .await
            .unwrap_or_default();

        // Re-hydrate scheduler queue from disk — tasks may have been
        // created before this server process started (or before any
        // execution loop was running).
        let task_store = self.task_store();
        let mut total_requeued: u32 = 0;
        for dept in &depts {
            let tasks = task_store
                .list_tasks(project_id, &dept.id)
                .await
                .unwrap_or_default();
            for task in tasks {
                if task.status == TaskStatus::Queued {
                    self.scheduler
                        .enqueue(&dept.id, &task.id, task.priority.clone(), task.created_at)
                        .await;
                    total_requeued += 1;
                }
            }
        }
        if total_requeued > 0 {
            tracing::info!(
                project_id = %project_id,
                requeued = total_requeued,
                "re-hydrated scheduler queue from persisted tasks"
            );
        }

        // Broadcast execution:started so the frontend gets immediate feedback
        let ws_msg = serde_json::json!({
            "type": "execution:started",
            "projectId": project_id,
            "departments": depts.len(),
            "queuedTasks": total_requeued,
        });
        let _ = self.ws_tx.send(ws_msg.to_string());

        // Initialize comms directories for all departments
        let dept_slugs: Vec<String> = depts.iter().map(|d| router::slugify(&d.name)).collect();
        crate::infrastructure::execute_task_runner::ensure_comms_dirs(
            &self.base_dir,
            project_id,
            &dept_slugs,
        )
        .await;

        for dept in depts {
            self.start_department_loop(project_id.to_string(), dept.id.clone(), interval)
                .await;
        }
    }

    /// Start a background opportunity scan loop for a project.
    /// The loop re-reads project settings on every cycle so changes apply
    /// without restarting the process.
    pub async fn start_project_opportunity_scan_loop(self: &Arc<Self>, project_id: String) {
        {
            let mut active = self.active_opportunity_scan_loops.lock().await;
            if active.contains(&project_id) {
                tracing::debug!(project_id = %project_id, "opportunity scan loop already running");
                return;
            }
            active.insert(project_id.clone());
        }

        let service = Arc::clone(self);
        let active_loops = Arc::clone(&self.active_opportunity_scan_loops);

        tokio::spawn(async move {
            tracing::info!(project_id = %project_id, "opportunity scan loop started");

            let mut first_tick = true;
            loop {
                let project = match service.project_store().get_project(&project_id).await {
                    Ok(Some(project)) => project,
                    Ok(None) => {
                        tracing::info!(
                            project_id = %project_id,
                            "project removed, stopping opportunity scan loop"
                        );
                        break;
                    }
                    Err(error) => {
                        tracing::warn!(
                            error = %error,
                            project_id = %project_id,
                            "failed to load project for opportunity scan loop"
                        );
                        tokio::time::sleep(Duration::from_secs(60)).await;
                        continue;
                    }
                };

                let interval = Duration::from_secs(
                    project.settings.opportunity_scan.normalized_interval_sec(),
                );
                if first_tick {
                    first_tick = false;
                } else {
                    tokio::time::sleep(interval).await;
                }

                match service
                    .monitoring
                    .scan_opportunities_if_enabled(&project_id, None)
                    .await
                {
                    Ok(Some(report)) => {
                        tracing::info!(
                            project_id = %project_id,
                            candidates = report.candidates_detected,
                            created = report.proposals_created,
                            "opportunity scan loop completed"
                        );
                    }
                    Ok(None) => {}
                    Err(error) => {
                        tracing::warn!(
                            error = %error,
                            project_id = %project_id,
                            "opportunity scan loop failed"
                        );
                    }
                }
            }

            active_loops.lock().await.remove(&project_id);
            tracing::info!(project_id = %project_id, "opportunity scan loop stopped");
        });
    }

    /// Start background opportunity scan loops for all projects.
    pub async fn start_all_opportunity_scan_loops(self: &Arc<Self>) {
        let projects = self
            .project_store()
            .list_projects()
            .await
            .unwrap_or_default();
        for project in projects {
            self.start_project_opportunity_scan_loop(project.id).await;
        }
    }

    // -- Store helpers (private) -------------------------------------------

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

    fn context_store(&self) -> SharedContextStore {
        SharedContextStore::new(self.base_dir.clone())
    }

    fn exec_ctx(&self) -> crate::infrastructure::execute_task_runner::ExecCtx<'_> {
        crate::infrastructure::execute_task_runner::ExecCtx {
            base_dir: &self.base_dir,
            scheduler: &self.scheduler,
            learning: &self.learning,
            cost_tracker: &self.cost_tracker,
            ws_tx: &self.ws_tx,
            health_checker: &self.health_checker,
            tool_registry: &self.tool_registry,
            cancel_signals: &self.cancel_signals,
            event_bus: &self.event_bus,
        }
    }

    // -- Core methods ------------------------------------------------------

    /// Create a new project.
    pub async fn create_project(
        &self,
        name: String,
        description: Option<String>,
        settings: Option<ProjectSettings>,
    ) -> Result<Project> {
        let now = Utc::now();
        let project = Project {
            id: Uuid::new_v4().to_string(),
            name,
            description,
            created_at: now,
            updated_at: now,
            settings: settings.unwrap_or_default(),
        };
        let store = self.project_store();
        store
            .ensure_dirs(&project.id)
            .await
            .with_context(|| format!("failed to ensure dirs for project {}", project.id))?;
        store
            .save_project(&project)
            .await
            .with_context(|| format!("failed to save project {}", project.id))?;

        tracing::info!(project_id = %project.id, name = %project.name, "project created");
        Ok(project)
    }

    /// Create a new department within a project.
    pub async fn create_department(
        &self,
        project_id: &str,
        name: String,
        category: DepartmentCategory,
        workdir: PathBuf,
        description: Option<String>,
        settings: Option<DepartmentSettings>,
    ) -> Result<Department> {
        // Validate workdir exists
        tokio::fs::metadata(&workdir)
            .await
            .with_context(|| format!("workdir does not exist: {}", workdir.display()))?;

        let now = Utc::now();
        let department = Department {
            id: Uuid::new_v4().to_string(),
            project_id: project_id.to_string(),
            name,
            description,
            category,
            workdir,
            created_at: now,
            updated_at: now,
            settings: settings.unwrap_or_default(),
        };

        let store = self.department_store();
        store
            .ensure_dirs(project_id, &department.id)
            .await
            .with_context(|| format!("failed to ensure dirs for department {}", department.id))?;
        store
            .save_department(&department)
            .await
            .with_context(|| format!("failed to save department {}", department.id))?;

        tracing::info!(
            project_id = %project_id,
            dept_id = %department.id,
            name = %department.name,
            "department created"
        );
        Ok(department)
    }

    /// Create a new agent within a department.
    pub async fn create_agent(
        &self,
        project_id: &str,
        dept_id: &str,
        name: String,
        agent_type: AgentType,
        role: AgentRole,
        model_override: Option<String>,
        settings: Option<AgentSettings>,
    ) -> Result<Agent> {
        let existing_agents = self
            .agent_store()
            .list_agents(project_id, dept_id)
            .await
            .with_context(|| format!("failed to load agents for department {dept_id}"))?;

        if !existing_agents.is_empty() {
            bail!("department {dept_id} already has an agent; only one agent per node is allowed");
        }

        let agent = Agent {
            id: Uuid::new_v4().to_string(),
            department_id: dept_id.to_string(),
            project_id: project_id.to_string(),
            name,
            agent_type,
            role,
            model_override,
            is_active: true,
            created_at: Utc::now(),
            settings: settings.unwrap_or_default(),
        };
        self.agent_store()
            .save_agent(&agent)
            .await
            .with_context(|| format!("failed to save agent {}", agent.id))?;

        tracing::info!(
            project_id = %project_id,
            dept_id = %dept_id,
            agent_id = %agent.id,
            name = %agent.name,
            "agent created"
        );
        Ok(agent)
    }

    /// Submit a new task into the department's queue.
    pub async fn submit_task(
        &self,
        project_id: &str,
        dept_id: &str,
        title: String,
        description: String,
        agent_id: &str,
    ) -> Result<Task> {
        self.submit_task_with_priority(
            project_id,
            dept_id,
            title,
            description,
            agent_id,
            None,
            TaskPriority::default(),
            0,
            vec![],
            None,
            vec![],
        )
        .await
    }

    /// Submit a new task with explicit priority.
    pub async fn submit_task_with_priority(
        &self,
        project_id: &str,
        dept_id: &str,
        title: String,
        description: String,
        agent_id: &str,
        proposal_id: Option<String>,
        priority: TaskPriority,
        max_retries: u32,
        tags: Vec<String>,
        category: Option<String>,
        depends_on: Vec<String>,
    ) -> Result<Task> {
        let now = Utc::now();
        let resolved_category = category.or_else(|| infer_task_category(&title, &description));

        // Determine initial status: Blocked if has unsatisfied deps
        let initial_status = if depends_on.is_empty() {
            TaskStatus::Queued
        } else {
            // Check if all deps are already completed
            let completed_ids: std::collections::HashSet<String> = {
                let mut ids = std::collections::HashSet::new();
                for dep_id in &depends_on {
                    if let Ok(Some(dep_task)) = self
                        .task_store()
                        .get_task(project_id, dept_id, dep_id)
                        .await
                    {
                        if dep_task.status == TaskStatus::Completed {
                            ids.insert(dep_id.clone());
                        }
                    }
                }
                ids
            };
            if depends_on.iter().all(|d| completed_ids.contains(d)) {
                TaskStatus::Queued
            } else {
                TaskStatus::Blocked
            }
        };

        let is_blocked = initial_status == TaskStatus::Blocked;
        let blocked_reason = if is_blocked {
            Some(format!("Waiting for: {}", depends_on.join(", ")))
        } else {
            None
        };
        let blocked_at = if is_blocked { Some(now) } else { None };

        let task = Task {
            id: Uuid::new_v4().to_string(),
            project_id: project_id.to_string(),
            department_id: dept_id.to_string(),
            proposal_id,
            assigned_agent_id: agent_id.to_string(),
            title,
            description,
            status: initial_status.clone(),
            priority: priority.clone(),
            result: None,
            created_at: now,
            started_at: None,
            completed_at: None,
            retry_count: 0,
            max_retries,
            retry_context: None,
            interactions: vec![],
            continuation_count: 0,
            tags,
            category: resolved_category,
            depends_on,
            blocked_reason,
            blocked_at,
            block_timeout_minutes: 60,
        };

        self.task_store()
            .save_task(&task)
            .await
            .with_context(|| format!("failed to save task {}", task.id))?;

        // Record timeline: TaskCreated
        let _ = crate::infrastructure::timeline_recorder::record_event(
            &self.base_dir,
            project_id,
            dept_id,
            &task.id,
            &crate::infrastructure::timeline_recorder::TimelineEvent {
                event_type:
                    crate::infrastructure::timeline_recorder::TimelineEventType::TaskCreated,
                timestamp: Utc::now(),
                detail: format!("Task created: {}", task.title),
                metadata: None,
            },
        )
        .await;

        if initial_status == TaskStatus::Blocked {
            // Record timeline: TaskBlocked
            let _ = crate::infrastructure::timeline_recorder::record_event(
                &self.base_dir,
                project_id,
                dept_id,
                &task.id,
                &crate::infrastructure::timeline_recorder::TimelineEvent {
                    event_type:
                        crate::infrastructure::timeline_recorder::TimelineEventType::TaskBlocked,
                    timestamp: Utc::now(),
                    detail: task.blocked_reason.clone().unwrap_or_default(),
                    metadata: None,
                },
            )
            .await;

            // Broadcast WS event
            let ws_blocked = serde_json::json!({
                "type": "task:blocked",
                "projectId": project_id,
                "departmentId": dept_id,
                "taskId": task.id,
                "reason": task.blocked_reason,
            });
            let _ = self.ws_tx.send(ws_blocked.to_string());
        } else {
            self.scheduler
                .enqueue(dept_id, &task.id, priority, now)
                .await;

            // Record timeline: TaskQueued
            let _ = crate::infrastructure::timeline_recorder::record_event(
                &self.base_dir,
                project_id,
                dept_id,
                &task.id,
                &crate::infrastructure::timeline_recorder::TimelineEvent {
                    event_type:
                        crate::infrastructure::timeline_recorder::TimelineEventType::TaskQueued,
                    timestamp: Utc::now(),
                    detail: format!("Enqueued with priority {:?}", task.priority),
                    metadata: None,
                },
            )
            .await;
        }

        tracing::info!(
            project_id = %project_id,
            dept_id = %dept_id,
            task_id = %task.id,
            status = ?initial_status,
            "task submitted"
        );
        Ok(task)
    }

    /// Re-create a failed/cancelled task as a new queued task and enqueue it.
    pub async fn retry_task(&self, project_id: &str, dept_id: &str, task_id: &str) -> Result<Task> {
        let store = self.task_store();
        let original = store
            .get_task(project_id, dept_id, task_id)
            .await?
            .with_context(|| format!("task not found: {task_id}"))?;

        if original.status != TaskStatus::Failed && original.status != TaskStatus::Cancelled {
            bail!(
                "can only retry failed or cancelled tasks (current status: {:?})",
                original.status
            );
        }

        let new_task = self
            .submit_task(
                project_id,
                dept_id,
                original.title,
                original.description,
                &original.assigned_agent_id,
            )
            .await?;

        tracing::info!(
            original_task_id = %task_id,
            new_task_id = %new_task.id,
            "retried failed task"
        );

        Ok(new_task)
    }

    /// Dequeue and execute the next task for a department.
    pub async fn execute_next_task(
        &self,
        project_id: &str,
        dept_id: &str,
    ) -> Result<Option<TaskResult>> {
        crate::infrastructure::execute_task_runner::execute_next_task(
            &self.exec_ctx(),
            project_id,
            dept_id,
        )
        .await
    }

    /// Approve a proposal and create tasks for each target department.
    pub async fn approve_proposal(
        &self,
        project_id: &str,
        proposal_id: &str,
        comment: Option<String>,
    ) -> Result<Vec<Task>> {
        let tasks = self
            .proposal_svc
            .approve_proposal(
                project_id,
                proposal_id,
                comment,
                &self.scheduler,
                &self.learning,
            )
            .await?;

        match self
            .monitoring
            .scan_opportunities_if_enabled(project_id, None)
            .await
        {
            Ok(Some(_)) | Ok(None) => {}
            Err(error) => {
                tracing::warn!(
                    error = %error,
                    project_id = %project_id,
                    proposal_id = %proposal_id,
                    "opportunity scan failed after proposal approval"
                );
            }
        }

        Ok(tasks)
    }

    /// Reject a proposal.
    pub async fn reject_proposal(&self, project_id: &str, proposal_id: &str) -> Result<()> {
        self.proposal_svc
            .reject_proposal(project_id, proposal_id)
            .await
    }

    /// Analyze a natural language message and route it as tasks to the
    /// appropriate departments/agents.
    ///
    /// If `target_dept_ids` is provided, tasks go only to those departments.
    /// If `target_agent_ids` is provided within a department, tasks go to those agents.
    /// Otherwise, the message is analyzed and routed based on keyword matching
    /// against department categories.
    pub async fn route_chat_message(
        &self,
        project_id: &str,
        message: &str,
        target_dept_ids: Option<&[String]>,
        target_agent_ids: Option<&[String]>,
        orchestrator_type_override: Option<&str>,
        orchestrator_model_override: Option<&str>,
    ) -> Result<(Vec<(Task, String, String)>, Option<String>)> {
        let dept_store = self.department_store();
        let agent_store = self.agent_store();

        let all_depts = dept_store
            .list_departments(project_id)
            .await
            .unwrap_or_default();

        if all_depts.is_empty() {
            anyhow::bail!("no departments in project");
        }

        // Determine which departments to target and per-department task info
        let mut orchestrator_reasoning: Option<String> = None;
        let mut ai_task_plan: Option<Vec<OrchestratorTaskPlan>> = None;

        let target_depts = if let Some(ids) = target_dept_ids {
            if ids.is_empty() {
                all_depts.clone()
            } else {
                all_depts
                    .iter()
                    .filter(|d| ids.contains(&d.id))
                    .cloned()
                    .collect::<Vec<_>>()
            }
        } else {
            // Try AI orchestration first, fall back to keyword matching
            let project = self
                .project_store()
                .get_project(project_id)
                .await
                .ok()
                .flatten();
            let orch_config = project.as_ref().map(|p| &p.settings.orchestrator);
            let orch_enabled = orch_config.is_some_and(|c| c.enabled);

            if let (true, Some(config)) = (orch_enabled, orch_config) {
                let agent_type = orchestrator_type_override
                    .and_then(|s| s.parse::<AgentType>().ok())
                    .unwrap_or_else(|| config.agent_type.clone());
                let model = orchestrator_model_override
                    .map(String::from)
                    .or_else(|| config.model_override.clone());

                match self
                    .orchestrate_with_ai(message, &all_depts, &agent_type, model.as_deref())
                    .await
                {
                    Ok(result) => {
                        orchestrator_reasoning = Some(result.reasoning.clone());
                        let matched: Vec<Department> = result
                            .tasks
                            .iter()
                            .filter_map(|t| {
                                all_depts.iter().find(|d| d.id == t.department_id).cloned()
                            })
                            .collect();
                        if matched.is_empty() {
                            tracing::warn!(
                                "AI orchestrator returned no valid departments, falling back to keyword matching"
                            );
                            let kw = self.match_departments_by_intent(message, &all_depts);
                            if kw.is_empty() { all_depts.clone() } else { kw }
                        } else {
                            ai_task_plan = Some(result.tasks);
                            matched
                        }
                    }
                    Err(e) => {
                        tracing::warn!(error = %e, "AI orchestration failed, falling back to keyword matching");
                        let matched = self.match_departments_by_intent(message, &all_depts);
                        if matched.is_empty() {
                            all_depts.clone()
                        } else {
                            matched
                        }
                    }
                }
            } else {
                let matched = self.match_departments_by_intent(message, &all_depts);
                if matched.is_empty() {
                    all_depts.clone()
                } else {
                    matched
                }
            }
        };

        let mut results = Vec::new();
        // Track plan_index → task_id for dependency wiring
        let mut plan_idx_to_task_id: HashMap<usize, String> = HashMap::new();
        // Track (plan_index, result_index) pairs for deferred dependency wiring
        let mut deferred_deps: Vec<(usize, usize)> = Vec::new();

        for dept in &target_depts {
            let agents = agent_store
                .list_agents(project_id, &dept.id)
                .await
                .unwrap_or_default();

            if agents.is_empty() {
                tracing::warn!(dept_id = %dept.id, "skipping department with no agents");
                continue;
            }

            // Pick agent: if target_agent_ids is set, filter to those; else pick first available
            let agent = if let Some(agent_ids) = target_agent_ids {
                agents
                    .iter()
                    .find(|a| a.is_active && agent_ids.contains(&a.id))
                    .or_else(|| agents.iter().find(|a| a.is_active))
            } else {
                // D-12: Smart agent selection
                let profiles = self.learning.get_agent_profiles(project_id, &dept.id).await;
                let selected_id = self
                    .scheduler
                    .select_best_agent(&agents, &profiles, None)
                    .await;
                match selected_id {
                    Some(ref id) => agents.iter().find(|a| a.id == *id),
                    None => agents.iter().find(|a| a.is_active),
                }
            };

            let agent = match agent {
                Some(a) => a,
                None => {
                    tracing::warn!(dept_id = %dept.id, "no active agent in department");
                    continue;
                }
            };

            // Use AI-generated task title/description if available
            let (task_title, task_desc, plan_index, depends_on_index) =
                if let Some(ref plans) = ai_task_plan {
                    if let Some((idx, plan)) = plans
                        .iter()
                        .enumerate()
                        .find(|(_, p)| p.department_id == dept.id)
                    {
                        (
                            plan.title.clone(),
                            plan.description.clone(),
                            Some(idx),
                            plan.depends_on_index,
                        )
                    } else {
                        (message.to_string(), message.to_string(), None, None)
                    }
                } else {
                    (message.to_string(), message.to_string(), None, None)
                };

            let task = self
                .submit_task(project_id, &dept.id, task_title, task_desc, &agent.id)
                .await?;

            let result_idx = results.len();
            if let Some(idx) = plan_index {
                plan_idx_to_task_id.insert(idx, task.id.clone());
                if depends_on_index.is_some() {
                    deferred_deps.push((idx, result_idx));
                }
            }

            results.push((task, dept.name.clone(), agent.name.clone()));
        }

        // Second pass: wire depends_on from plan_index → actual task IDs
        if let Some(ref plans) = ai_task_plan {
            for (plan_idx, result_idx) in deferred_deps {
                if let Some(dep_idx) = plans[plan_idx].depends_on_index {
                    if let Some(dep_task_id) = plan_idx_to_task_id.get(&dep_idx) {
                        let (ref mut task, _, _) = results[result_idx];
                        task.depends_on = vec![dep_task_id.clone()];
                        task.mark_blocked(format!("Waiting for task {dep_task_id} to complete"));

                        // Persist updated task
                        let _ = self.task_store().save_task(task).await;

                        // Broadcast blocked event
                        let ws_blocked = serde_json::json!({
                            "type": "task:blocked",
                            "projectId": project_id,
                            "departmentId": task.department_id,
                            "taskId": task.id,
                            "reason": task.blocked_reason,
                        });
                        let _ = self.ws_tx.send(ws_blocked.to_string());

                        // Record timeline event
                        let _ = crate::infrastructure::timeline_recorder::record_event(
                            &self.base_dir,
                            project_id,
                            &task.department_id,
                            &task.id,
                            &crate::infrastructure::timeline_recorder::TimelineEvent {
                                event_type: crate::infrastructure::timeline_recorder::TimelineEventType::TaskBlocked,
                                timestamp: Utc::now(),
                                detail: format!("Blocked: waiting for dependency {dep_task_id}"),
                                metadata: None,
                            },
                        ).await;
                    }
                }
            }
        }

        Ok((results, orchestrator_reasoning))
    }

    /// Route a chat message into queued tasks and ensure execution loops
    /// are running so the tasks start immediately.
    pub async fn route_chat_message_and_start_execution(
        self: &Arc<Self>,
        project_id: &str,
        message: &str,
        target_dept_ids: Option<&[String]>,
        target_agent_ids: Option<&[String]>,
        interval: Duration,
        orchestrator_type_override: Option<&str>,
        orchestrator_model_override: Option<&str>,
    ) -> Result<(Vec<(Task, String, String)>, Option<String>)> {
        let (results, reasoning) = self
            .route_chat_message(
                project_id,
                message,
                target_dept_ids,
                target_agent_ids,
                orchestrator_type_override,
                orchestrator_model_override,
            )
            .await?;

        if !results.is_empty() && !self.is_project_running(project_id).await {
            self.start_all_department_loops(project_id, interval).await;
        }

        Ok((results, reasoning))
    }

    /// Simple keyword-based intent matching against department categories.
    fn match_departments_by_intent(
        &self,
        message: &str,
        departments: &[Department],
    ) -> Vec<Department> {
        self.orchestrator
            .match_departments_by_intent(message, departments)
            .into_iter()
            .cloned()
            .collect()
    }

    /// Use an AI agent to analyze user intent and produce a structured routing plan.
    async fn orchestrate_with_ai(
        &self,
        message: &str,
        departments: &[Department],
        agent_type: &AgentType,
        model_override: Option<&str>,
    ) -> Result<OrchestratorResult> {
        self.orchestrator
            .orchestrate_with_ai(message, departments, agent_type, model_override)
            .await
    }

    /// Get the orchestrator configuration for a project.
    pub async fn get_orchestrator_config(&self, project_id: &str) -> Result<OrchestratorConfig> {
        self.orchestrator.get_orchestrator_config(project_id).await
    }

    /// Update the orchestrator configuration for a project.
    pub async fn update_orchestrator_config(
        &self,
        project_id: &str,
        enabled: Option<bool>,
        agent_type: Option<&str>,
        model_override: Option<&str>,
    ) -> Result<OrchestratorConfig> {
        self.orchestrator
            .update_orchestrator_config(project_id, enabled, agent_type, model_override)
            .await
    }

    /// Build an aggregated dashboard view for a project.
    pub async fn get_dashboard_summary(&self, project_id: &str) -> Result<DashboardData> {
        self.monitoring.get_dashboard_summary(project_id).await
    }

    // -- Patrol & SharedContext (delegated to monitoring) -----------------

    /// Run patrol analysis on a department.
    pub async fn run_patrol(&self, project_id: &str, dept_id: &str) -> Result<PatrolResult> {
        self.monitoring.run_patrol(project_id, dept_id).await
    }

    pub async fn scan_opportunities(
        &self,
        project_id: &str,
        dept_filter: Option<&str>,
    ) -> Result<OpportunityScanReport> {
        self.monitoring
            .scan_opportunities(project_id, dept_filter)
            .await
    }

    pub async fn list_opportunities(&self, project_id: &str) -> Result<Vec<Proposal>> {
        self.monitoring.list_opportunities(project_id).await
    }

    pub async fn list_opportunity_signals(
        &self,
        project_id: &str,
        dept_filter: Option<&str>,
    ) -> Result<Vec<OpportunitySignal>> {
        self.monitoring
            .list_opportunity_signals(project_id, dept_filter)
            .await
    }

    /// List all shared contexts for a project.
    pub async fn list_shared_contexts(&self, project_id: &str) -> Result<Vec<SharedContext>> {
        self.monitoring.list_shared_contexts(project_id).await
    }

    // -- Autonomy Metrics ---------------------------------------------------

    /// Gather autonomy metrics for a project.
    pub async fn get_autonomy_metrics(&self, project_id: &str) -> Result<serde_json::Value> {
        self.monitoring.get_autonomy_metrics(project_id).await
    }

    // -- Enqueue and Execute ------------------------------------------------

    /// Enqueue a task to the scheduler and execute it. Used by webhook auto-execution.
    pub async fn enqueue_and_execute(
        &self,
        project_id: &str,
        dept_id: &str,
        task_id: &str,
        priority: TaskPriority,
        created_at: chrono::DateTime<Utc>,
    ) {
        self.scheduler
            .enqueue(dept_id, task_id, priority, created_at)
            .await;
        if let Err(e) = self.execute_next_task(project_id, dept_id).await {
            tracing::warn!(error = %e, "enqueue_and_execute: execution failed");
        }
    }

    // -- GitHub Polling -------------------------------------------------------

    /// Start a background polling loop that fetches GitHub issues and creates tasks.
    pub fn start_github_polling(self: &Arc<Self>, project_id: &str) {
        self.integration_svc.start_github_polling(
            project_id,
            Arc::new(self.scheduler.clone()),
            self.base_dir.clone(),
        );
    }

    // -----------------------------------------------------------------------
    // Workflow Template methods
    // -----------------------------------------------------------------------

    pub async fn create_workflow_template(
        &self,
        project_id: &str,
        name: String,
        description: String,
        steps: Vec<crate::domain::project::workflow_template::TemplateStep>,
    ) -> Result<crate::domain::project::workflow_template::WorkflowTemplate> {
        use crate::adapters::outbound::persistence::workflow_template_store::WorkflowTemplateStore;
        use crate::domain::project::workflow_template::{WorkflowTemplate, extract_variables};

        // Validate department IDs exist
        let dept_store = self.department_store();
        for step in &steps {
            if dept_store
                .get_department(project_id, &step.department_id)
                .await?
                .is_none()
            {
                bail!("department {} not found", step.department_id);
            }
        }

        // Extract variables from all patterns
        let mut all_vars = Vec::new();
        let mut seen = HashSet::new();
        for step in &steps {
            for v in extract_variables(&step.title_pattern) {
                if seen.insert(v.clone()) {
                    all_vars.push(v);
                }
            }
            for v in extract_variables(&step.description_pattern) {
                if seen.insert(v.clone()) {
                    all_vars.push(v);
                }
            }
        }

        let now = Utc::now();
        let template = WorkflowTemplate {
            id: Uuid::new_v4().to_string(),
            project_id: project_id.to_string(),
            name,
            description,
            steps,
            created_at: now,
            updated_at: now,
            variables: all_vars,
        };

        let store = WorkflowTemplateStore::new(self.base_dir.clone());
        store.save_template(&template).await?;
        Ok(template)
    }

    pub async fn execute_workflow_template(
        &self,
        project_id: &str,
        template_id: &str,
        variables: &HashMap<String, String>,
    ) -> Result<Vec<(Task, String, String)>> {
        use crate::adapters::outbound::persistence::workflow_template_store::WorkflowTemplateStore;
        use crate::domain::project::workflow_template::substitute_variables;

        let store = WorkflowTemplateStore::new(self.base_dir.clone());
        let template = store
            .get_template(project_id, template_id)
            .await?
            .ok_or_else(|| anyhow::anyhow!("workflow template {template_id} not found"))?;

        let agent_store = self.agent_store();
        let dept_store = self.department_store();
        let mut results = Vec::new();
        let mut step_idx_to_task_id: HashMap<usize, String> = HashMap::new();

        for (idx, step) in template.steps.iter().enumerate() {
            let title = substitute_variables(&step.title_pattern, variables);
            let description = substitute_variables(&step.description_pattern, variables);

            let dept = dept_store
                .get_department(project_id, &step.department_id)
                .await?
                .ok_or_else(|| anyhow::anyhow!("department {} not found", step.department_id))?;

            let agents = agent_store
                .list_agents(project_id, &step.department_id)
                .await
                .unwrap_or_default();
            let agent = agents
                .iter()
                .find(|a| a.is_active)
                .ok_or_else(|| anyhow::anyhow!("no active agent in dept {}", step.department_id))?;

            // Build depends_on from step reference
            let depends_on: Vec<String> = step
                .depends_on_step
                .and_then(|dep_idx| step_idx_to_task_id.get(&dep_idx).cloned())
                .into_iter()
                .collect();

            let task = self
                .submit_task_with_priority(
                    project_id,
                    &step.department_id,
                    title,
                    description,
                    &agent.id,
                    None,
                    step.priority.clone(),
                    0,
                    vec![],
                    step.category.clone(),
                    depends_on,
                )
                .await?;

            step_idx_to_task_id.insert(idx, task.id.clone());
            results.push((task, dept.name.clone(), agent.name.clone()));
        }

        Ok(results)
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::project::proposal::*;

    #[tokio::test]
    async fn create_project_and_retrieve_dashboard() {
        let tmp = tempfile::tempdir().unwrap();
        let service = ProjectService::new(
            tmp.path().to_path_buf(),
            Arc::new(
                crate::application::ports::tool_provider_registry::ToolProviderRegistry::new(),
            ),
        );

        let project = service
            .create_project("Test".into(), Some("desc".into()), None)
            .await
            .unwrap();

        let dashboard = service.get_dashboard_summary(&project.id).await.unwrap();

        assert_eq!(dashboard.project_name, "Test");
        assert!(dashboard.departments.is_empty());
        assert_eq!(dashboard.pending_proposals, 0);
        assert_eq!(dashboard.active_tasks, 0);
    }

    #[tokio::test]
    async fn create_department_validates_workdir() {
        let tmp = tempfile::tempdir().unwrap();
        let service = ProjectService::new(
            tmp.path().to_path_buf(),
            Arc::new(
                crate::application::ports::tool_provider_registry::ToolProviderRegistry::new(),
            ),
        );

        let project = service
            .create_project("P".into(), None, None)
            .await
            .unwrap();

        // Valid workdir
        let dept = service
            .create_department(
                &project.id,
                "Backend".into(),
                DepartmentCategory::Backend,
                tmp.path().to_path_buf(),
                None,
                None,
            )
            .await;
        assert!(dept.is_ok());

        // Invalid workdir
        let bad = service
            .create_department(
                &project.id,
                "Bad".into(),
                DepartmentCategory::Frontend,
                PathBuf::from("/nonexistent/path/xyz"),
                None,
                None,
            )
            .await;
        assert!(bad.is_err());
    }

    #[tokio::test]
    async fn submit_task_enqueues() {
        let tmp = tempfile::tempdir().unwrap();
        let service = ProjectService::new(
            tmp.path().to_path_buf(),
            Arc::new(
                crate::application::ports::tool_provider_registry::ToolProviderRegistry::new(),
            ),
        );

        let project = service
            .create_project("P".into(), None, None)
            .await
            .unwrap();
        let dept = service
            .create_department(
                &project.id,
                "BE".into(),
                DepartmentCategory::Backend,
                tmp.path().to_path_buf(),
                None,
                None,
            )
            .await
            .unwrap();
        let agent = service
            .create_agent(
                &project.id,
                &dept.id,
                "Agent1".into(),
                AgentType::Claude,
                AgentRole {
                    name: "dev".into(),
                    description: "Developer".into(),
                    capabilities: vec![],
                },
                None,
                None,
            )
            .await
            .unwrap();

        let task = service
            .submit_task(
                &project.id,
                &dept.id,
                "Fix bug".into(),
                "Fix the null check".into(),
                &agent.id,
            )
            .await
            .unwrap();

        assert_eq!(task.status, TaskStatus::Queued);
        assert_eq!(task.assigned_agent_id, agent.id);

        // Verify it's in the queue
        let queue_len = service.scheduler.get_queue_length(&dept.id).await;
        assert_eq!(queue_len, 1);
    }

    #[tokio::test]
    async fn create_agent_rejects_multiple_agents_in_same_department() {
        let tmp = tempfile::tempdir().unwrap();
        let service = ProjectService::new(
            tmp.path().to_path_buf(),
            Arc::new(
                crate::application::ports::tool_provider_registry::ToolProviderRegistry::new(),
            ),
        );

        let project = service
            .create_project("P".into(), None, None)
            .await
            .unwrap();
        let dept = service
            .create_department(
                &project.id,
                "BE".into(),
                DepartmentCategory::Backend,
                tmp.path().to_path_buf(),
                None,
                None,
            )
            .await
            .unwrap();

        service
            .create_agent(
                &project.id,
                &dept.id,
                "Agent1".into(),
                AgentType::Claude,
                AgentRole {
                    name: "dev".into(),
                    description: "Developer".into(),
                    capabilities: vec![],
                },
                None,
                None,
            )
            .await
            .unwrap();

        let second = service
            .create_agent(
                &project.id,
                &dept.id,
                "Agent2".into(),
                AgentType::Codex,
                AgentRole {
                    name: "dev".into(),
                    description: "Developer".into(),
                    capabilities: vec![],
                },
                None,
                None,
            )
            .await;

        assert!(second.is_err());
    }

    #[tokio::test]
    async fn route_chat_message_starts_execution_loops_when_tasks_are_created() {
        let tmp = tempfile::tempdir().unwrap();
        let service = Arc::new(ProjectService::new(
            tmp.path().to_path_buf(),
            Arc::new(
                crate::application::ports::tool_provider_registry::ToolProviderRegistry::new(),
            ),
        ));

        let project = service
            .create_project("P".into(), None, None)
            .await
            .unwrap();
        let dept = service
            .create_department(
                &project.id,
                "BE".into(),
                DepartmentCategory::Backend,
                tmp.path().to_path_buf(),
                None,
                None,
            )
            .await
            .unwrap();
        service
            .create_agent(
                &project.id,
                &dept.id,
                "Agent1".into(),
                AgentType::Codex,
                AgentRole {
                    name: "dev".into(),
                    description: "Developer".into(),
                    capabilities: vec![],
                },
                None,
                None,
            )
            .await
            .unwrap();

        let (results, _reasoning) = service
            .route_chat_message_and_start_execution(
                &project.id,
                "Implement API endpoint",
                Some(std::slice::from_ref(&dept.id)),
                None,
                Duration::from_secs(5),
                None,
                None,
            )
            .await
            .unwrap();

        assert_eq!(results.len(), 1);
        assert!(service.is_project_running(&project.id).await);
    }

    #[tokio::test]
    async fn reject_proposal_sets_status() {
        let tmp = tempfile::tempdir().unwrap();
        let service = ProjectService::new(
            tmp.path().to_path_buf(),
            Arc::new(
                crate::application::ports::tool_provider_registry::ToolProviderRegistry::new(),
            ),
        );

        // Create a proposal directly via store
        let proposal = Proposal {
            id: "prop-1".into(),
            project_id: "proj-1".into(),
            source_department_id: "dept-be".into(),
            source_agent_id: "agent-1".into(),
            target_department_ids: vec!["dept-fe".into()],
            title: "Test proposal".into(),
            description: "desc".into(),
            reason: "reason".into(),
            estimated_impact: Impact::Medium,
            proposal_kind: ProposalKind::Task,
            category: ProposalCategory::General,
            origin: ProposalOrigin::Manual,
            confidence_score: 0.5,
            risk_score: 0.0,
            estimated_effort: EstimatedEffort::Small,
            source_signals: vec![],
            execution_plan_summary: None,
            suggested_task_count: 1,
            requires_user_review: false,
            cli_enriched: false,
            fingerprint: String::new(),
            status: ProposalStatus::Pending,
            user_comment: None,
            created_at: Utc::now(),
            reviewed_at: None,
        };
        service
            .proposal_store()
            .save_proposal(&proposal)
            .await
            .unwrap();

        service.reject_proposal("proj-1", "prop-1").await.unwrap();

        let updated = service
            .proposal_store()
            .get_proposal("proj-1", "prop-1")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(updated.status, ProposalStatus::Rejected);
        assert!(updated.reviewed_at.is_some());
    }

    #[tokio::test]
    async fn approve_proposal_creates_tasks() {
        let tmp = tempfile::tempdir().unwrap();
        let service = ProjectService::new(
            tmp.path().to_path_buf(),
            Arc::new(
                crate::application::ports::tool_provider_registry::ToolProviderRegistry::new(),
            ),
        );

        // Setup: project + department + agent
        let project = service
            .create_project("P".into(), None, None)
            .await
            .unwrap();
        let dept = service
            .create_department(
                &project.id,
                "FE".into(),
                DepartmentCategory::Frontend,
                tmp.path().to_path_buf(),
                None,
                None,
            )
            .await
            .unwrap();
        let _agent = service
            .create_agent(
                &project.id,
                &dept.id,
                "FE Agent".into(),
                AgentType::Claude,
                AgentRole {
                    name: "fe-dev".into(),
                    description: "Frontend dev".into(),
                    capabilities: vec![],
                },
                None,
                None,
            )
            .await
            .unwrap();

        // Create a proposal targeting this department
        let proposal = Proposal {
            id: "prop-2".into(),
            project_id: project.id.clone(),
            source_department_id: "dept-be".into(),
            source_agent_id: "agent-be".into(),
            target_department_ids: vec![dept.id.clone()],
            title: "API migration".into(),
            description: "Update frontend for new API".into(),
            reason: "Backend API changed".into(),
            estimated_impact: Impact::High,
            proposal_kind: ProposalKind::Task,
            category: ProposalCategory::CrossDeptFollowUp,
            origin: ProposalOrigin::Manual,
            confidence_score: 0.7,
            risk_score: 0.0,
            estimated_effort: EstimatedEffort::Medium,
            source_signals: vec![],
            execution_plan_summary: Some("Update frontend consumers".into()),
            suggested_task_count: 1,
            requires_user_review: true,
            cli_enriched: false,
            fingerprint: String::new(),
            status: ProposalStatus::Pending,
            user_comment: None,
            created_at: Utc::now(),
            reviewed_at: None,
        };
        service
            .proposal_store()
            .save_proposal(&proposal)
            .await
            .unwrap();

        // Approve
        let tasks = service
            .approve_proposal(&project.id, "prop-2", Some("Please prioritize".into()))
            .await
            .unwrap();

        assert_eq!(tasks.len(), 1);
        assert!(tasks[0].title.contains("[Proposal]"));
        assert!(tasks[0].description.contains("Please prioritize"));
        assert_eq!(tasks[0].department_id, dept.id);

        // Verify proposal status
        let updated = service
            .proposal_store()
            .get_proposal(&project.id, "prop-2")
            .await
            .unwrap()
            .unwrap();
        assert_eq!(updated.status, ProposalStatus::Approved);
    }

    #[tokio::test]
    async fn dashboard_includes_departments_and_agents() {
        let tmp = tempfile::tempdir().unwrap();
        let service = ProjectService::new(
            tmp.path().to_path_buf(),
            Arc::new(
                crate::application::ports::tool_provider_registry::ToolProviderRegistry::new(),
            ),
        );

        let project = service
            .create_project("Dashboard Test".into(), None, None)
            .await
            .unwrap();
        let dept = service
            .create_department(
                &project.id,
                "BE".into(),
                DepartmentCategory::Backend,
                tmp.path().to_path_buf(),
                None,
                None,
            )
            .await
            .unwrap();
        let _agent = service
            .create_agent(
                &project.id,
                &dept.id,
                "Agent".into(),
                AgentType::Claude,
                AgentRole {
                    name: "dev".into(),
                    description: "Dev".into(),
                    capabilities: vec![],
                },
                None,
                None,
            )
            .await
            .unwrap();

        let dashboard = service.get_dashboard_summary(&project.id).await.unwrap();

        assert_eq!(dashboard.project_name, "Dashboard Test");
        assert_eq!(dashboard.departments.len(), 1);
        assert_eq!(dashboard.departments[0].agents.len(), 1);
        assert_eq!(dashboard.departments[0].department.name, "BE");
    }

    fn test_service() -> ProjectService {
        ProjectService::new(
            PathBuf::from("/tmp/test-agent-company"),
            Arc::new(
                crate::application::ports::tool_provider_registry::ToolProviderRegistry::new(),
            ),
        )
    }

    #[tokio::test]
    async fn pause_resume_department_loop() {
        let svc = test_service();
        assert!(!svc.is_department_paused("proj1", "dept1").await);
        svc.pause_department_loop("proj1", "dept1").await;
        assert!(svc.is_department_paused("proj1", "dept1").await);
        svc.resume_department_loop("proj1", "dept1").await;
        assert!(!svc.is_department_paused("proj1", "dept1").await);
    }

    #[tokio::test]
    async fn loop_statuses_empty_when_no_loops() {
        let svc = test_service();
        let statuses = svc.get_loop_statuses("proj1").await;
        assert!(statuses.is_empty());
    }

    #[tokio::test]
    async fn loop_statuses_reflects_paused() {
        let svc = test_service();
        // Simulate an active loop
        svc.active_loops
            .lock()
            .await
            .insert("proj1:dept1".to_string());
        svc.active_loops
            .lock()
            .await
            .insert("proj1:dept2".to_string());
        // Pause one
        svc.pause_department_loop("proj1", "dept1").await;
        let statuses = svc.get_loop_statuses("proj1").await;
        assert_eq!(statuses.len(), 2);
        let dept1 = statuses
            .iter()
            .find(|s| s.department_id == "dept1")
            .unwrap();
        let dept2 = statuses
            .iter()
            .find(|s| s.department_id == "dept2")
            .unwrap();
        assert_eq!(dept1.status, "paused");
        assert_eq!(dept2.status, "running");
    }
}
