use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex, Notify, broadcast};
use uuid::Uuid;

use crate::adapters::outbound::persistence::{
    agent_store::AgentStore, department_store::DepartmentStore, project_store::ProjectStore,
    proposal_store::ProposalStore, shared_context_store::SharedContextStore, task_store::TaskStore,
};
use crate::application::usecases::comms::{archiver, guide, router, scanner};
use crate::application::usecases::cross_department::{
    event_bus::{ProjectEvent, ProjectEventBus},
    impact_detector,
    patrol_analyzer::{self, PatrolResult},
    proposal_generator,
};
use crate::application::usecases::task_execution::{
    difficulty_scorer,
    executor::{ExecutionOutcome, TaskExecutor},
    prompt_builder,
    scheduler::TaskScheduler,
};
use crate::domain::project::entities::*;
use crate::domain::project::proposal::*;
use crate::domain::project::shared_context::*;
use crate::domain::project::task::*;
use crate::application::usecases::external_intake::discord_connector::DiscordConnector;
use crate::application::usecases::external_intake::slack_connector::SlackConnector;
use crate::application::usecases::task_execution::ab_experiment;
use crate::application::usecases::task_execution::shadow_executor::{self, ShadowExecutor};
use crate::infrastructure::cost_tracker::{CostRecord, CostTracker};
use crate::infrastructure::health_checker::HealthChecker;
use crate::infrastructure::http_provider::{self, HttpProvider};
use crate::infrastructure::learning_service::LearningService;
use crate::infrastructure::migration;
use crate::infrastructure::monitoring_service::MonitoringService;
use crate::infrastructure::orchestrator_service::OrchestratorService;
use crate::infrastructure::provider_factory;
use crate::infrastructure::task_execution_service::TaskExecutionService;

// ---------------------------------------------------------------------------
// Orchestrator types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
pub struct OrchestratorResult {
    pub tasks: Vec<OrchestratorTaskPlan>,
    pub reasoning: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OrchestratorTaskPlan {
    pub department_id: String,
    pub title: String,
    pub description: String,
    /// Index of the task this depends on (0-based within the tasks array).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depends_on_index: Option<usize>,
}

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

// ---------------------------------------------------------------------------
// DashboardData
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
    monitoring: MonitoringService,
}

fn infer_task_category(title: &str, description: &str) -> Option<String> {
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
    ];
    for (cat, keywords) in &categories {
        if keywords.iter().any(|kw| text.contains(kw)) {
            return Some(cat.to_string());
        }
    }
    None
}

impl ProjectService {
    pub fn new(base_dir: PathBuf) -> Self {
        let (ws_tx, _) = broadcast::channel(512);
        let learning = LearningService::new(base_dir.clone());
        let cost_tracker = CostTracker::new(base_dir.clone());
        let health_checker = Arc::new(HealthChecker::new());
        health_checker.start_background_loop();

        let orchestrator = OrchestratorService::new(base_dir.clone());
        let task_exec = TaskExecutionService::new(base_dir.clone());
        let monitoring = MonitoringService::new(
            base_dir.clone(),
            ws_tx.clone(),
            Arc::clone(&health_checker),
            CostTracker::new(base_dir.clone()),
        );

        Self {
            base_dir,
            event_bus: ProjectEventBus::new(),
            scheduler: TaskScheduler::new(),
            learning,
            cost_tracker,
            ws_tx,
            active_loops: Arc::new(Mutex::new(HashSet::new())),
            paused_loops: Arc::new(Mutex::new(HashSet::new())),
            cancel_signals: Arc::new(Mutex::new(HashMap::new())),
            github_processed: Arc::new(Mutex::new(HashMap::new())),
            health_checker,
            orchestrator,
            task_exec,
            monitoring,
        }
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

    pub fn monitoring(&self) -> &MonitoringService {
        &self.monitoring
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
        let question_text = task.interactions.last().map(|i| i.question.clone()).unwrap_or_default();
        if let Some(last) = task.interactions.last_mut() {
            last.response = Some(response.to_string());
            last.responded_at = Some(Utc::now());
        }

        // Record autonomy audit for manual answer
        {
            let project = self.project_store().get_project(project_id).await.ok().flatten();
            let autonomy = project.as_ref().map(|p| p.settings.autonomy_level).unwrap_or(0);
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
                &self.base_dir, project_id, &audit_decision,
            ).await {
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

    /// List recent completed/failed/cancelled tasks across all departments.
    pub async fn list_execution_history(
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
        self.ensure_comms_dirs(project_id, &dept_slugs).await;

        for dept in depts {
            self.start_department_loop(project_id.to_string(), dept.id.clone(), interval)
                .await;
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

    /// D-12: Auto anomaly detection after episode recording.
    async fn auto_detect_and_alert(&self, project_id: &str) {
        use crate::infrastructure::anomaly_detector;
        use crate::adapters::outbound::persistence::episode_store::EpisodeStore;

        let departments = self.department_store().list_departments(project_id).await.unwrap_or_default();
        let ep_store = EpisodeStore::new(self.base_dir.clone());
        let episodes = ep_store.list_all_project_episodes(project_id).await.unwrap_or_default();

        // Get budget info
        let budget_limit = self.project_store().get_project(project_id).await
            .ok().flatten()
            .and_then(|p| p.settings.budget_config)
            .and_then(|b| b.monthly_limit_usd);
        let current_cost = self.cost_tracker.get_monthly_total(project_id).await.unwrap_or(0.0);

        let new_alerts = anomaly_detector::detect_anomalies(
            &self.base_dir, project_id, &departments, &episodes, budget_limit, current_cost,
        ).await;

        for alert in &new_alerts {
            if anomaly_detector::record_alert(&self.base_dir, alert).await.is_ok() {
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
                    if let Ok(Some(dep_task)) = self.task_store().get_task(project_id, dept_id, dep_id).await {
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
            &self.base_dir, project_id, dept_id, &task.id,
            &crate::infrastructure::timeline_recorder::TimelineEvent {
                event_type: crate::infrastructure::timeline_recorder::TimelineEventType::TaskCreated,
                timestamp: Utc::now(),
                detail: format!("Task created: {}", task.title),
                metadata: None,
            },
        ).await;

        if initial_status == TaskStatus::Blocked {
            // Record timeline: TaskBlocked
            let _ = crate::infrastructure::timeline_recorder::record_event(
                &self.base_dir, project_id, dept_id, &task.id,
                &crate::infrastructure::timeline_recorder::TimelineEvent {
                    event_type: crate::infrastructure::timeline_recorder::TimelineEventType::TaskBlocked,
                    timestamp: Utc::now(),
                    detail: task.blocked_reason.clone().unwrap_or_default(),
                    metadata: None,
                },
            ).await;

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
                &self.base_dir, project_id, dept_id, &task.id,
                &crate::infrastructure::timeline_recorder::TimelineEvent {
                    event_type: crate::infrastructure::timeline_recorder::TimelineEventType::TaskQueued,
                    timestamp: Utc::now(),
                    detail: format!("Enqueued with priority {:?}", task.priority),
                    metadata: None,
                },
            ).await;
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
    ///
    /// Returns `Ok(Some(result))` on success, `Ok(None)` if no tasks are
    /// queued, or an error if execution fails.
    pub async fn execute_next_task(
        &self,
        project_id: &str,
        dept_id: &str,
    ) -> Result<Option<TaskResult>> {
        // 1. Dequeue
        let task_id = match self.scheduler.dequeue(dept_id).await {
            Some(id) => id,
            None => return Ok(None),
        };

        let task_store = self.task_store();
        let mut task = match task_store.get_task(project_id, dept_id, &task_id).await? {
            Some(t) => t,
            None => {
                tracing::warn!(task_id = %task_id, "dequeued task not found in store");
                return Ok(None);
            }
        };

        // 2. Find best available agent (D-12: smart selection with profiles + load balancing)
        let agents = self
            .agent_store()
            .list_agents(project_id, dept_id)
            .await
            .unwrap_or_default();
        let profiles = self.learning.get_agent_profiles(project_id, dept_id).await;
        let agent_id = match self
            .scheduler
            .select_best_agent(&agents, &profiles, task.category.as_deref())
            .await
        {
            Some(id) => id,
            None => {
                // Re-enqueue the task since no agent is available
                self.scheduler
                    .enqueue(dept_id, &task_id, task.priority.clone(), task.created_at)
                    .await;
                tracing::warn!(dept_id = %dept_id, "no available agent, task re-enqueued");
                return Ok(None);
            }
        };
        let agent = agents
            .iter()
            .find(|a| a.id == agent_id)
            .with_context(|| format!("agent {agent_id} disappeared from list"))?;

        // 3. Load department
        let dept = self
            .department_store()
            .get_department(project_id, dept_id)
            .await?
            .with_context(|| format!("department not found: {dept_id}"))?;

        // 4. Load pending shared contexts for this project
        let pending_contexts = self
            .context_store()
            .list_contexts(project_id)
            .await
            .unwrap_or_default();

        // 5. Mark running
        task.status = TaskStatus::Running;
        task.started_at = Some(Utc::now());
        task_store.save_task(&task).await?;
        self.scheduler.mark_running(&agent_id, &task_id).await;

        // Broadcast task:started event
        let ws_started = serde_json::json!({
            "type": "task:started",
            "projectId": project_id,
            "departmentId": dept_id,
            "taskId": task.id,
            "agentId": agent_id,
            "title": task.title,
        });
        let _ = self.ws_tx.send(ws_started.to_string());

        // Record timeline: TaskStarted
        let _ = crate::infrastructure::timeline_recorder::record_event(
            &self.base_dir, project_id, dept_id, &task_id,
            &crate::infrastructure::timeline_recorder::TimelineEvent {
                event_type: crate::infrastructure::timeline_recorder::TimelineEventType::TaskStarted,
                timestamp: Utc::now(),
                detail: format!("Agent {} started execution", agent_id),
                metadata: Some(serde_json::json!({"agent_id": agent_id})),
            },
        ).await;

        // 6. Load project name and autonomy level for prompts
        let project = self.project_store().get_project(project_id).await?;
        let project_name = project
            .as_ref()
            .map(|p| p.name.clone())
            .unwrap_or_else(|| project_id.to_string());
        let autonomy_level = project
            .as_ref()
            .map(|p| p.settings.autonomy_level)
            .unwrap_or(0);

        // 6b. Load agent memory for learned context
        let agent_memory = self
            .learning
            .get_agent_memory(project_id, dept_id, &agent_id)
            .await
            .ok()
            .flatten();

        // 6c. Load project-level insights with relevance filtering
        let all_insights = self
            .learning
            .list_insights(project_id)
            .await
            .unwrap_or_default();
        // Extract task keywords for relevance scoring
        let task_keywords: Vec<String> = format!("{} {}", task.title, task.description)
            .split_whitespace()
            .map(|w| w.to_lowercase())
            .filter(|w| w.len() >= 3)
            .collect();
        // Score and sort: own-dept first, then by keyword relevance
        let mut scored: Vec<_> = all_insights
            .into_iter()
            .map(|i| {
                let is_own_dept = i.department_id == dept_id;
                let desc_lower = i.description.to_lowercase();
                let relevance: u32 = task_keywords
                    .iter()
                    .filter(|kw| desc_lower.contains(kw.as_str()))
                    .count() as u32;
                (i, is_own_dept, relevance)
            })
            .collect();
        scored.sort_by(|a, b| {
            b.1.cmp(&a.1) // own-dept first
                .then(b.2.cmp(&a.2)) // then by relevance
        });
        let dept_insights: Vec<_> = scored.into_iter().take(5).map(|(i, _, _)| i).collect();

        // 6d. Check if this is a continuation (has interactions with response)
        let is_continuation = task
            .interactions
            .last()
            .is_some_and(|i| i.response.is_some());

        let task_prompt_override = if is_continuation {
            let last_response = task
                .interactions
                .last()
                .and_then(|i| i.response.as_deref())
                .unwrap_or("");
            Some(prompt_builder::build_continuation_prompt(
                &task,
                last_response,
            ))
        } else {
            None
        };

        // 7. Execute
        let exec_start = std::time::Instant::now();
        let executor = TaskExecutor::new(project_name.clone(), self.base_dir.clone());

        // Resolve model override and routing rule from project settings (with dept override)
        let routing_rule = project.as_ref().and_then(|p| {
            let cat = task.category.as_deref().unwrap_or("default");
            crate::application::usecases::task_execution::routing_optimizer::resolve_routing_rule(
                &p.settings.model_routing,
                &dept.settings.model_routing,
                cat,
            )
        });
        let model_override = project.as_ref().and_then(|p| {
            prompt_builder::resolve_model_for_task(
                agent,
                task.category.as_deref(),
                &p.settings.model_routing,
            )
        });

        // Score task difficulty for smart routing
        let has_cross_dept = !task.interactions.is_empty(); // rough proxy
        let difficulty = difficulty_scorer::score(&task, has_cross_dept);
        tracing::info!(
            task_id = %task.id,
            difficulty_score = difficulty.score,
            difficulty_level = %difficulty.level,
            factors = ?difficulty.factors,
            "task difficulty scored"
        );

        // Budget check: verify project hasn't exceeded budget limits
        if let Some(ref proj) = project {
            if let Some(ref budget) = proj.settings.budget_config {
                if let Ok(status) = self.cost_tracker.check_budget(project_id, budget).await {
                    if status.alert {
                        tracing::warn!(
                            project_id = %project_id,
                            usage_pct = status.usage_pct,
                            "Budget alert threshold reached"
                        );
                        let _ = self.ws_tx.send(serde_json::json!({
                            "type": "budget:warning",
                            "project_id": project_id,
                            "usage_pct": status.usage_pct,
                            "monthly_total": status.monthly_total,
                        }).to_string());
                    }
                    if status.exceeded {
                        match budget.enforcement_mode {
                            BudgetEnforcementMode::Hard => {
                                tracing::error!(
                                    project_id = %project_id,
                                    "Budget exceeded (hard mode) — blocking task execution"
                                );
                                task.status = TaskStatus::Failed;
                                task.result = Some(TaskResult {
                                    summary: "Budget exceeded — task blocked by hard enforcement".into(),
                                    files_changed: vec![],
                                    stdout_excerpt: None,
                                    duration_sec: 0,
                                    trajectory: vec![],
                                });
                                let _ = task_store.save_task(&task).await;
                                return Ok(None);
                            }
                            BudgetEnforcementMode::Soft => {
                                tracing::warn!(
                                    project_id = %project_id,
                                    "Budget exceeded (soft mode) — continuing with warning"
                                );
                            }
                        }
                    }
                }
            }
        }

        // Department-level budget check
        if let Some(ref dept_budget) = dept.settings.budget_config {
            if let Ok(status) = self.cost_tracker.check_department_budget(project_id, dept_id, dept_budget).await {
                if status.alert {
                    tracing::warn!(
                        project_id = %project_id,
                        department_id = %dept_id,
                        usage_pct = status.usage_pct,
                        "Department budget alert threshold reached"
                    );
                }
                if status.exceeded {
                    match dept_budget.enforcement_mode {
                        BudgetEnforcementMode::Hard => {
                            tracing::error!(
                                project_id = %project_id,
                                department_id = %dept_id,
                                "Department budget exceeded (hard mode) — blocking task execution"
                            );
                            task.status = TaskStatus::Failed;
                            task.result = Some(TaskResult {
                                summary: "Department budget exceeded — task blocked by hard enforcement".into(),
                                files_changed: vec![],
                                stdout_excerpt: None,
                                duration_sec: 0,
                                trajectory: vec![],
                            });
                            let _ = task_store.save_task(&task).await;
                            return Ok(None);
                        }
                        BudgetEnforcementMode::Soft => {
                            tracing::warn!(
                                project_id = %project_id,
                                department_id = %dept_id,
                                "Department budget exceeded (soft mode) — continuing with warning"
                            );
                        }
                    }
                }
            }
        }

        // Pre-execution cost estimation check
        if let Some(ref proj) = project {
            let budget = proj.settings.budget_config.as_ref()
                .or(dept.settings.budget_config.as_ref());
            let est_model = model_override.as_deref().unwrap_or("default");
            if let Ok(estimate) = self.cost_tracker.estimate_task_cost(
                project_id, est_model, &task.description, budget,
            ).await {
                if estimate.would_exceed_per_task {
                    if let Some(b) = budget {
                        if matches!(b.enforcement_mode, BudgetEnforcementMode::Hard) {
                            tracing::error!(
                                task_id = %task.id,
                                estimated_cost = estimate.estimated_cost_usd,
                                "Estimated cost exceeds per-task limit (hard mode) — blocking"
                            );
                            task.status = TaskStatus::Failed;
                            task.result = Some(TaskResult {
                                summary: format!(
                                    "Estimated cost ${:.4} exceeds per-task limit — blocked",
                                    estimate.estimated_cost_usd
                                ),
                                files_changed: vec![],
                                stdout_excerpt: None,
                                duration_sec: 0,
                                trajectory: vec![],
                            });
                            let _ = task_store.save_task(&task).await;
                            return Ok(None);
                        }
                    }
                }
            }
        }

        // Routing optimizer: if enabled, use cost/quality profiles to select best model
        let model_override = if let Some(ref proj) = project {
            if proj.settings.optimizer_enabled {
                if let Some(ref rule) = routing_rule {
                    if rule.cost_weight > 0.0 {
                        match self.cost_tracker.get_model_profiles(project_id, 7).await {
                            Ok(profiles) if !profiles.is_empty() => {
                                use crate::application::usecases::task_execution::routing_optimizer::RoutingOptimizer;
                                match RoutingOptimizer::optimize_route(rule, &profiles, &difficulty.level.to_string()) {
                                    Some(optimized) => {
                                        tracing::info!(
                                            task_id = %task.id,
                                            model = %optimized.model_id,
                                            score = optimized.score,
                                            "Optimizer selected model: {}",
                                            optimized.reasoning
                                        );
                                        Some(optimized.model_id)
                                    }
                                    None => model_override,
                                }
                            }
                            _ => model_override,
                        }
                    } else {
                        model_override
                    }
                } else {
                    model_override
                }
            } else {
                model_override
            }
        } else {
            model_override
        };

        // A/B experiment: check if there's a running experiment for this category
        let ab_model_override = if let Some(cat) = task.category.as_deref() {
            match ab_experiment::find_running_experiment(&self.base_dir, project_id, cat).await {
                Ok(Some(exp)) => {
                    let is_b = ab_experiment::assign_variant(exp.traffic_split);
                    let selected = if is_b { &exp.model_b } else { &exp.model_a };
                    tracing::info!(
                        task_id = %task.id,
                        experiment_id = %exp.id,
                        variant = if is_b { "B" } else { "A" },
                        model = %selected,
                        "A/B experiment: assigned variant"
                    );
                    Some((exp.id.clone(), selected.clone(), is_b))
                }
                _ => None,
            }
        } else {
            None
        };

        // Override model if A/B experiment selected a variant
        let model_override = if let Some((_, ref model, _)) = ab_model_override {
            Some(model.clone())
        } else {
            model_override
        };

        // Record routing decision for audit log
        {
            use crate::infrastructure::routing_audit::{RoutingDecision, RoutingReason};
            let selected_model = model_override.as_deref().unwrap_or("default").to_string();
            let reason = if let Some((ref exp_id, _, is_b)) = ab_model_override {
                RoutingReason::Experiment {
                    experiment_id: exp_id.clone(),
                    variant: if is_b { "B".into() } else { "A".into() },
                }
            } else if routing_rule.as_ref().map_or(false, |r| r.cost_weight > 0.0)
                && project.as_ref().map_or(false, |p| p.settings.optimizer_enabled)
            {
                RoutingReason::Optimizer {
                    score: 0.0,
                    cost_weight: routing_rule.as_ref().map_or(0.0, |r| r.cost_weight),
                }
            } else if routing_rule.is_some() {
                RoutingReason::CategoryRule {
                    category: task.category.as_deref().unwrap_or("default").to_string(),
                }
            } else {
                RoutingReason::Default
            };
            let decision = RoutingDecision {
                task_id: task_id.clone(),
                department_id: dept_id.to_string(),
                timestamp: Utc::now(),
                difficulty_level: difficulty.level.to_string(),
                selected_model,
                selection_reason: reason,
                candidates: vec![],
            };
            if let Err(e) = crate::infrastructure::routing_audit::record_decision(
                &self.base_dir, project_id, &decision
            ).await {
                tracing::warn!(error = %e, "Failed to record routing decision");
            }
        }

        // Auto-register HTTP endpoints from project settings into health checker
        if let Some(ref proj) = project {
            for (cat, rule) in &proj.settings.model_routing {
                if let Some(ref cfg) = rule.provider_config {
                    if let Some(ref ep) = cfg.endpoint {
                        self.health_checker.register_endpoint(cat, ep).await;
                    }
                }
            }
            if let Some(ref shadow_cfg) = proj.settings.shadow_mode {
                if let Some(ref pcfg) = shadow_cfg.shadow_provider_config {
                    if let Some(ref ep) = pcfg.endpoint {
                        self.health_checker.register_endpoint("shadow", ep).await;
                    }
                }
            }
        }

        // Create provider via factory (respects provider_type, health, and difficulty-based routing)
        let workdir_str = dept.workdir.to_string_lossy().to_string();
        let task_provider = provider_factory::create_provider(
            agent,
            &workdir_str,
            routing_rule.as_ref(),
            Some(&self.health_checker),
            Some(&difficulty),
        );

        // Create cancel signal for this task
        let cancel_signal = Arc::new(Notify::new());
        self.cancel_signals
            .lock()
            .await
            .insert(task_id.clone(), cancel_signal.clone());

        let exec_result = executor
            .execute_task(
                &task,
                agent,
                &dept,
                &pending_contexts,
                &self.ws_tx,
                project_id,
                dept_id,
                &agent_id,
                agent_memory.as_ref(),
                autonomy_level,
                &dept_insights,
                cancel_signal,
                task_prompt_override.as_deref(),
                model_override.clone(),
                Some(task_provider),
            )
            .await;

        // Clean up cancel signal
        self.cancel_signals.lock().await.remove(&task_id);

        let duration_sec = exec_start.elapsed().as_secs();

        // 8. Update task based on result
        match exec_result {
            Ok(ExecutionOutcome::QuestionDetected {
                question,
                options,
                partial_output,
                files_changed: _,
                duration_sec: _,
            }) => {
                self.scheduler.mark_completed(&agent_id).await;

                // Record interaction
                task.interactions.push(InteractionRecord {
                    question: question.clone(),
                    options: options.clone(),
                    response: None,
                    agent_output_before_question: partial_output,
                    asked_at: Utc::now(),
                    responded_at: None,
                    auto_resolved: None,
                });

                // Try auto-resolve based on autonomy level
                let auto_answer = crate::infrastructure::autonomy_audit::try_auto_resolve_question(
                    autonomy_level,
                    &question,
                    &options,
                );

                if let Some(ref answer) = auto_answer {
                    // Auto-resolve: record response on the interaction
                    if let Some(last) = task.interactions.last_mut() {
                        last.response = Some(answer.clone());
                        last.responded_at = Some(Utc::now());
                        last.auto_resolved = Some(true);
                    }
                    task.continuation_count += 1;
                    task.status = TaskStatus::Queued;
                    task.started_at = None;
                    task_store.save_task(&task).await?;

                    // Record autonomy audit
                    let audit_decision = crate::infrastructure::autonomy_audit::AutonomyDecision {
                        id: Uuid::new_v4().to_string(),
                        project_id: project_id.to_string(),
                        timestamp: Utc::now(),
                        decision_type: crate::infrastructure::autonomy_audit::AutonomyDecisionType::QuestionAutoResolved {
                            task_id: task.id.clone(),
                            department_id: dept_id.to_string(),
                            question: question.clone(),
                            auto_response: answer.clone(),
                            had_options: !options.is_empty(),
                        },
                        autonomy_level,
                        outcome: crate::infrastructure::autonomy_audit::AutonomyOutcome::Success,
                    };
                    if let Err(e) = crate::infrastructure::autonomy_audit::record_decision(
                        &self.base_dir, project_id, &audit_decision,
                    ).await {
                        tracing::warn!(error = %e, "Failed to record autonomy audit for auto-resolve");
                    }

                    // Re-enqueue the task
                    self.scheduler
                        .enqueue(dept_id, &task.id, task.priority.clone(), task.created_at)
                        .await;

                    // Broadcast auto-resolved event
                    let ws_auto = serde_json::json!({
                        "type": "task:auto_resolved",
                        "projectId": project_id,
                        "departmentId": dept_id,
                        "taskId": task.id,
                        "agentId": agent_id,
                        "question": question,
                        "autoResponse": answer,
                        "autonomyLevel": autonomy_level,
                    });
                    let _ = self.ws_tx.send(ws_auto.to_string());

                    tracing::info!(
                        task_id = %task.id,
                        autonomy_level = autonomy_level,
                        "question auto-resolved"
                    );

                    Ok(None)
                } else {
                    task.status = TaskStatus::WaitingForInput;
                    task_store.save_task(&task).await?;

                    // Broadcast task:waiting_for_input
                    let ws_waiting = serde_json::json!({
                        "type": "task:waiting_for_input",
                        "projectId": project_id,
                        "departmentId": dept_id,
                        "taskId": task.id,
                        "agentId": agent_id,
                        "question": question,
                        "options": options,
                    });
                    let _ = self.ws_tx.send(ws_waiting.to_string());

                    tracing::info!(
                        task_id = %task.id,
                        "task waiting for user input"
                    );

                    Ok(None)
                }
            }
            Ok(ExecutionOutcome::Completed(result)) => {
                task.status = TaskStatus::Completed;
                task.completed_at = Some(Utc::now());
                task.result = Some(result.clone());
                task_store.save_task(&task).await?;
                self.scheduler.mark_completed(&agent_id).await;

                // Record timeline: TaskCompleted
                let _ = crate::infrastructure::timeline_recorder::record_event(
                    &self.base_dir, project_id, dept_id, &task_id,
                    &crate::infrastructure::timeline_recorder::TimelineEvent {
                        event_type: crate::infrastructure::timeline_recorder::TimelineEventType::TaskCompleted,
                        timestamp: Utc::now(),
                        detail: result.summary.clone(),
                        metadata: Some(serde_json::json!({"duration_sec": duration_sec})),
                    },
                ).await;

                // Unblock dependent tasks across the project
                if let Ok(all_depts) = self.department_store().list_departments(project_id).await {
                    for dep in &all_depts {
                        if let Ok(dept_tasks) = task_store.list_tasks(project_id, &dep.id).await {
                            for mut blocked_task in dept_tasks {
                                if blocked_task.status == TaskStatus::Blocked
                                    && blocked_task.depends_on.contains(&task_id)
                                {
                                    // Check if all deps are now satisfied
                                    let mut completed_ids = std::collections::HashSet::new();
                                    for dep_id in &blocked_task.depends_on {
                                        if *dep_id == task_id {
                                            completed_ids.insert(dep_id.clone());
                                        } else if let Ok(Some(dt)) = task_store.get_task(project_id, &dep.id, dep_id).await {
                                            if dt.status == TaskStatus::Completed {
                                                completed_ids.insert(dep_id.clone());
                                            }
                                        }
                                        // Also search in other departments
                                        for other_dep in &all_depts {
                                            if other_dep.id != dep.id {
                                                if let Ok(Some(dt)) = task_store.get_task(project_id, &other_dep.id, dep_id).await {
                                                    if dt.status == TaskStatus::Completed {
                                                        completed_ids.insert(dep_id.clone());
                                                    }
                                                }
                                            }
                                        }
                                    }
                                    if blocked_task.dependencies_satisfied(&completed_ids) {
                                        blocked_task.status = TaskStatus::Queued;
                                        blocked_task.blocked_reason = None;
                                        blocked_task.blocked_at = None;
                                        let _ = task_store.save_task(&blocked_task).await;
                                        self.scheduler
                                            .enqueue(&dep.id, &blocked_task.id, blocked_task.priority.clone(), blocked_task.created_at)
                                            .await;

                                        // Record timeline: TaskUnblocked
                                        let _ = crate::infrastructure::timeline_recorder::record_event(
                                            &self.base_dir, project_id, &dep.id, &blocked_task.id,
                                            &crate::infrastructure::timeline_recorder::TimelineEvent {
                                                event_type: crate::infrastructure::timeline_recorder::TimelineEventType::TaskUnblocked,
                                                timestamp: Utc::now(),
                                                detail: "Dependencies satisfied, task unblocked".to_string(),
                                                metadata: None,
                                            },
                                        ).await;

                                        let ws_unblocked = serde_json::json!({
                                            "type": "task:unblocked",
                                            "projectId": project_id,
                                            "departmentId": dep.id,
                                            "taskId": blocked_task.id,
                                        });
                                        let _ = self.ws_tx.send(ws_unblocked.to_string());

                                        tracing::info!(
                                            task_id = %blocked_task.id,
                                            "blocked task unblocked after dependency completed"
                                        );
                                    }
                                }
                            }
                        }
                    }
                }

                // 8b. Record cost
                let model_used = model_override.as_deref().unwrap_or("default");
                let tokens_in = http_provider::estimate_tokens(&task.description);
                let tokens_out =
                    http_provider::estimate_tokens(result.stdout_excerpt.as_deref().unwrap_or(""));
                let cost_usd = http_provider::estimate_cost(model_used, tokens_in, tokens_out);
                let output_text = result.stdout_excerpt.as_deref().unwrap_or("");
                let quality_score = Some(
                    crate::application::usecases::task_execution::quality_scorer::score_output(
                        &task.description, output_text, difficulty.score,
                    ).0
                );
                let cost_record = CostRecord {
                    task_id: task_id.clone(),
                    department_id: dept_id.to_string(),
                    agent_id: agent_id.clone(),
                    model_id: model_used.to_string(),
                    tokens_in,
                    tokens_out,
                    cost_usd,
                    latency_ms: duration_sec * 1000,
                    timestamp: Utc::now(),
                    difficulty_level: Some(difficulty.level.to_string()),
                    quality_score,
                };
                if let Err(e) = self.cost_tracker.record(project_id, &cost_record).await {
                    tracing::warn!(error = %e, "Failed to record cost");
                }

                // D-12: Circuit breaker — record success
                let provider_name = format!("{:?}", agent.agent_type).to_lowercase();
                self.health_checker.record_success(&provider_name).await;

                // Record A/B experiment observation if applicable
                if let Some((ref exp_id, ref _model, is_b)) = ab_model_override {
                    let obs = ab_experiment::ExperimentObservation {
                        experiment_id: exp_id.clone(),
                        task_id: task_id.clone(),
                        model_used: model_used.to_string(),
                        is_model_b: is_b,
                        quality_score: {
                            let ab_output = result.stdout_excerpt.as_deref().unwrap_or("");
                            crate::application::usecases::task_execution::quality_scorer::score_output(
                                &task.description, ab_output, difficulty.score,
                            ).0
                        },
                        latency_ms: (duration_sec * 1000) as f64,
                        cost_usd,
                        timestamp: Utc::now(),
                    };
                    if let Err(e) = ab_experiment::save_observation(&self.base_dir, project_id, &obs).await {
                        tracing::warn!(error = %e, "Failed to record A/B experiment observation");
                    }

                    // Recompute metrics and check auto-promote
                    if let Ok(Some(mut exp)) = ab_experiment::get_experiment(&self.base_dir, project_id, exp_id).await {
                        let _ = ab_experiment::recompute_metrics(&self.base_dir, project_id, &mut exp).await;
                        if ab_experiment::auto_complete_if_significant(&mut exp) {
                            tracing::info!(
                                experiment_id = %exp.id,
                                winner = ?exp.metrics.winner,
                                "A/B experiment auto-completed"
                            );
                            // Apply winner to routing rules
                            if let Some(ref winner_model) = exp.metrics.winner {
                                let store = ProjectStore::new(self.base_dir.clone());
                                if let Ok(Some(mut proj)) = store.get_project(project_id).await {
                                    let category = exp.category.clone();
                                    if let Some(rule) = proj.settings.model_routing.get_mut(&category) {
                                        let old_preferred = rule.preferred_model.clone();
                                        rule.preferred_model = winner_model.clone();
                                        rule.fallback_model = Some(old_preferred);
                                    } else {
                                        proj.settings.model_routing.insert(
                                            category.clone(),
                                            crate::domain::project::entities::ModelRoutingRule {
                                                preferred_model: winner_model.clone(),
                                                fallback_model: None,
                                                provider_type: None,
                                                provider_config: None,
                                                cost_weight: 0.0,
                                                max_cost_per_task: None,
                                            },
                                        );
                                    }
                                    let _ = store.save_project(&proj).await;
                                    let _ = self.ws_tx.send(serde_json::json!({
                                        "type": "routing:experiment_winner",
                                        "project_id": project_id,
                                        "experiment_id": exp.id,
                                        "category": exp.category,
                                        "winner": winner_model,
                                    }).to_string());
                                }
                            }
                        }
                        let _ = ab_experiment::save_experiment(&self.base_dir, project_id, &exp).await;
                    }
                }

                // 8c. Shadow mode — run same prompt against shadow model if configured
                if let Some(ref proj) = project {
                    if let Some(ref shadow_cfg) = proj.settings.shadow_mode {
                        if shadow_cfg.enabled {
                            // Shadow sampling: only run shadow on a fraction of tasks
                            let should_shadow = {
                                let nanos = std::time::SystemTime::now()
                                    .duration_since(std::time::UNIX_EPOCH)
                                    .unwrap_or_default()
                                    .subsec_nanos();
                                (nanos % 10000) as f64 / 10000.0 < shadow_cfg.sample_rate
                            };
                            if !should_shadow {
                                tracing::debug!(
                                    task_id = %task.id,
                                    sample_rate = shadow_cfg.sample_rate,
                                    "Shadow execution skipped (sampling)"
                                );
                            } else {
                            let shadow_provider: Arc<dyn crate::application::ports::model_provider::ModelProvider> =
                                if let Some(ref pcfg) = shadow_cfg.shadow_provider_config {
                                    match HttpProvider::from_provider_config(pcfg) {
                                        Some(hp) => Arc::new(hp),
                                        None => {
                                            tracing::warn!("Shadow provider config invalid, skipping shadow execution");
                                            Arc::new(crate::infrastructure::cli_provider::CliProvider::new("claude", &workdir_str))
                                        }
                                    }
                                } else {
                                    Arc::new(crate::infrastructure::cli_provider::CliProvider::new("claude", &workdir_str))
                                };

                            let primary_provider: Arc<dyn crate::application::ports::model_provider::ModelProvider> =
                                Arc::new(crate::infrastructure::cli_provider::CliProvider::new(
                                    prompt_builder::agent_type_to_binary(&agent.agent_type),
                                    &workdir_str,
                                ));

                            let shadow_exec = ShadowExecutor::new(
                                primary_provider,
                                shadow_provider,
                                shadow_cfg.shadow_model_id.clone(),
                            );

                            let system_prompt = prompt_builder::build_system_prompt(
                                agent, &dept, &project_name, None,
                                agent_memory.as_ref(), autonomy_level, &dept_insights,
                            );
                            let shadow_prompt = format!("{}", task.description);

                            tokio::spawn({
                                let base_dir = self.base_dir.clone();
                                let project_id = project_id.to_string();
                                let task_id = task_id.clone();
                                let model_override = model_override.clone();
                                async move {
                                    match shadow_exec.execute_with_shadow(
                                        &shadow_prompt,
                                        &system_prompt,
                                        model_override.as_deref(),
                                        &task_id,
                                    ).await {
                                        Ok((_primary, shadow_result)) => {
                                            if let Err(e) = shadow_executor::save_shadow_result(
                                                &base_dir, &project_id, &shadow_result,
                                            ).await {
                                                tracing::warn!(error = %e, "Failed to save shadow result");
                                            }
                                            tracing::info!(
                                                task_id = %task_id,
                                                quality = shadow_result.quality_score,
                                                "Shadow execution completed"
                                            );

                                            // Auto-apply recommendations if enabled
                                            let store = ProjectStore::new(base_dir.clone());
                                            if let Ok(Some(mut proj)) = store.get_project(&project_id).await {
                                                if proj.settings.auto_apply_recommendations {
                                                    if let Ok(results) = shadow_executor::read_shadow_results(&base_dir, &project_id).await {
                                                        use crate::application::usecases::task_execution::routing_recommendation as rr;
                                                        let recs = rr::generate_recommendations(
                                                            &results,
                                                            &proj.settings.model_routing,
                                                        );
                                                        let mut applied_any = false;
                                                        for rec in &recs {
                                                            if rec.status == rr::RecommendationStatus::Pending {
                                                                rr::apply_recommendation_to_settings(&mut proj.settings, rec);
                                                                // Save applied record for rollback
                                                                let applied_record = rr::AppliedRecommendationRecord {
                                                                    recommendation_id: rec.id.clone(),
                                                                    category: rec.category.clone(),
                                                                    previous_model: rec.current_primary.clone(),
                                                                    new_model: rec.recommended_model.clone(),
                                                                    applied_at: chrono::Utc::now(),
                                                                    reverted_at: None,
                                                                    quality_before: rec.evidence.primary_avg_quality,
                                                                };
                                                                let _ = rr::save_applied_record(&base_dir, &project_id, &applied_record).await;
                                                                let _ = rr::update_recommendation_status(
                                                                    &base_dir, &project_id, &rec.id, rr::RecommendationStatus::Applied,
                                                                ).await;
                                                                applied_any = true;
                                                                tracing::info!(
                                                                    rec_id = %rec.id,
                                                                    recommended_model = %rec.recommended_model,
                                                                    "Auto-applied shadow recommendation"
                                                                );
                                                            }
                                                        }
                                                        if applied_any {
                                                            let _ = store.save_project(&proj).await;
                                                        }
                                                        let _ = rr::save_recommendations(&base_dir, &project_id, &recs).await;
                                                    }
                                                }
                                            }
                                        }
                                        Err(e) => {
                                            tracing::warn!(error = %e, "Shadow execution failed");
                                        }
                                    }
                                }
                            });
                            } // end else should_shadow
                        }
                    }
                }

                // 8d. Notify Slack/Discord if integrations are configured
                {
                    use crate::adapters::outbound::persistence::integration_store::IntegrationStore;
                    use crate::domain::project::integration::IntegrationStatus;
                    let int_store = IntegrationStore::new(self.base_dir.clone());
                    let integrations = int_store.list_integrations(project_id).await.unwrap_or_default();
                    for integ in &integrations {
                        if integ.status != IntegrationStatus::Active {
                            continue;
                        }
                        match integ.kind.as_str() {
                            "slack" => {
                                if let Some(url) = integ.config.get("webhook_url").and_then(|v| v.as_str()) {
                                    let connector = SlackConnector::new(url);
                                    let pn = project_name.clone();
                                    let dn = dept.name.clone();
                                    let tt = task.title.clone();
                                    let tid = task_id.clone();
                                    let summary = result.summary.clone();
                                    tokio::spawn(async move {
                                        if let Err(e) = connector.notify_task_completed(&pn, &dn, &tt, &tid, &summary).await {
                                            tracing::warn!(error = %e, "Slack notification failed");
                                        }
                                    });
                                }
                            }
                            "discord" => {
                                if let Some(url) = integ.config.get("webhook_url").and_then(|v| v.as_str()) {
                                    let connector = DiscordConnector::new(url);
                                    let pn = project_name.clone();
                                    let dn = dept.name.clone();
                                    let tt = task.title.clone();
                                    let tid = task_id.clone();
                                    let summary = result.summary.clone();
                                    tokio::spawn(async move {
                                        if let Err(e) = connector.notify_task_completed(&pn, &dn, &tt, &tid, &summary).await {
                                            tracing::warn!(error = %e, "Discord notification failed");
                                        }
                                    });
                                }
                            }
                            _ => {}
                        }
                    }
                }

                // 9. Record episode for learning
                let episode_result = self
                    .learning
                    .record_episode(
                        project_id,
                        dept_id,
                        &agent_id,
                        &task_id,
                        &task.title,
                        &result,
                        duration_sec,
                        true,
                        task.category.as_deref(),
                    )
                    .await;

                // D-12: Auto anomaly detection after episode
                self.auto_detect_and_alert(project_id).await;

                // E-1: Auto-apply learning feedback to routing if enabled
                {
                    let store = ProjectStore::new(self.base_dir.clone());
                    if let Ok(Some(mut proj)) = store.get_project(project_id).await {
                        if proj.settings.auto_apply_learning_feedback {
                            if let Ok(feedback) = self.learning.compute_routing_feedback(project_id).await {
                                if !feedback.suggestions.is_empty() && feedback.episode_count >= 10 {
                                    let mut applied_any = false;
                                    for suggestion in &feedback.suggestions {
                                        if suggestion.confidence >= 0.10 && suggestion.evidence_tasks >= 5 {
                                            // Apply suggestion to model routing
                                            let entry = proj.settings.model_routing
                                                .entry(suggestion.category.clone())
                                                .or_insert_with(|| ModelRoutingRule {
                                                    preferred_model: suggestion.current_model.clone(),
                                                    fallback_model: None,
                                                    provider_type: None,
                                                    provider_config: None,
                                                    cost_weight: 0.0,
                                                    max_cost_per_task: None,
                                                });
                                            let old_model = entry.preferred_model.clone();
                                            entry.preferred_model = suggestion.suggested_model.clone();
                                            entry.fallback_model = Some(old_model.clone());
                                            applied_any = true;

                                            tracing::info!(
                                                category = %suggestion.category,
                                                old_model = %old_model,
                                                new_model = %suggestion.suggested_model,
                                                confidence = suggestion.confidence,
                                                evidence = suggestion.evidence_tasks,
                                                "Auto-applied learning feedback to routing"
                                            );

                                            // Record in routing audit log
                                            {
                                                use crate::infrastructure::routing_audit::{RoutingDecision, RoutingReason};
                                                let decision = RoutingDecision {
                                                    task_id: task_id.clone(),
                                                    department_id: dept_id.to_string(),
                                                    timestamp: Utc::now(),
                                                    difficulty_level: "n/a".to_string(),
                                                    selected_model: suggestion.suggested_model.clone(),
                                                    selection_reason: RoutingReason::LearningFeedback {
                                                        old_model: old_model.clone(),
                                                        confidence: suggestion.confidence,
                                                        evidence_tasks: suggestion.evidence_tasks,
                                                    },
                                                    candidates: vec![],
                                                };
                                                let _ = crate::infrastructure::routing_audit::record_decision(
                                                    &self.base_dir, project_id, &decision,
                                                ).await;
                                            }
                                        }
                                    }
                                    if applied_any {
                                        let _ = store.save_project(&proj).await;
                                        let _ = self.ws_tx.send(serde_json::json!({
                                            "type": "routing:learning_feedback_applied",
                                            "project_id": project_id,
                                            "suggestions_applied": feedback.suggestions.len(),
                                            "episode_count": feedback.episode_count,
                                        }).to_string());
                                    }
                                }
                            }
                        }
                    }
                }

                // 9b. Auto-review for low-risk completed tasks (autonomy level 3+)
                if let Ok(episode) = &episode_result {
                    if let Ok(Some(project)) = self.project_store().get_project(project_id).await {
                        if project.settings.autonomy_level >= 3 {
                            let task_cat = task.category.as_deref();
                            let policy = &project.settings.auto_execution_policy;
                            let is_allowed = task_cat
                                .map(|c| policy.allowed_categories.iter().any(|ac| ac == c))
                                .unwrap_or(false);
                            if is_allowed || result.files_changed.len() <= 3 {
                                let _ = self
                                    .learning
                                    .update_episode_feedback(project_id, dept_id, &episode.id, true)
                                    .await;
                                tracing::info!(
                                    task_id = %task_id,
                                    episode_id = %episode.id,
                                    "auto-approved completed task (autonomy >= 3)"
                                );
                            }
                        }
                    }
                }

                // 10. Detect cross-department impacts
                self.process_cross_department_impacts(project_id, dept_id, &dept, &result)
                    .await;

                // 10b. Process comms messages written by the agent
                self.process_comms_messages(project_id, dept_id, &dept)
                    .await;

                // 11. Publish task completed event
                self.event_bus
                    .publish(
                        project_id,
                        ProjectEvent::TaskCompleted {
                            project_id: project_id.to_string(),
                            department_id: dept_id.to_string(),
                            task: task.clone(),
                        },
                    )
                    .await;

                // 12. Broadcast task:completed via WebSocket
                let ws_completed = serde_json::json!({
                    "type": "task:completed",
                    "projectId": project_id,
                    "departmentId": dept_id,
                    "taskId": task.id,
                    "agentId": agent_id,
                    "result": result,
                });
                let _ = self.ws_tx.send(ws_completed.to_string());

                Ok(Some(result))
            }
            Err(e) => {
                self.scheduler.mark_completed(&agent_id).await;

                // Record failed episode
                let fail_result = TaskResult {
                    summary: e.to_string(),
                    files_changed: vec![],
                    stdout_excerpt: None,
                    duration_sec,
                    trajectory: vec![],
                };
                let _ = self
                    .learning
                    .record_episode(
                        project_id,
                        dept_id,
                        &agent_id,
                        &task_id,
                        &task.title,
                        &fail_result,
                        duration_sec,
                        false,
                        task.category.as_deref(),
                    )
                    .await;

                // D-12: Auto anomaly detection after failed episode
                self.auto_detect_and_alert(project_id).await;

                // Notify Slack/Discord on failure
                {
                    use crate::adapters::outbound::persistence::integration_store::IntegrationStore;
                    use crate::domain::project::integration::IntegrationStatus;
                    let int_store = IntegrationStore::new(self.base_dir.clone());
                    let integrations = int_store.list_integrations(project_id).await.unwrap_or_default();
                    let error_msg = e.to_string();
                    for integ in &integrations {
                        if integ.status != IntegrationStatus::Active {
                            continue;
                        }
                        match integ.kind.as_str() {
                            "slack" => {
                                if let Some(url) = integ.config.get("webhook_url").and_then(|v| v.as_str()) {
                                    let connector = SlackConnector::new(url);
                                    let pn = project_name.clone();
                                    let dn = dept.name.clone();
                                    let tt = task.title.clone();
                                    let tid = task_id.clone();
                                    let em = error_msg.clone();
                                    tokio::spawn(async move {
                                        if let Err(e) = connector.notify_task_failed(&pn, &dn, &tt, &tid, &em).await {
                                            tracing::warn!(error = %e, "Slack failure notification failed");
                                        }
                                    });
                                }
                            }
                            "discord" => {
                                if let Some(url) = integ.config.get("webhook_url").and_then(|v| v.as_str()) {
                                    let connector = DiscordConnector::new(url);
                                    let pn = project_name.clone();
                                    let dn = dept.name.clone();
                                    let tt = task.title.clone();
                                    let tid = task_id.clone();
                                    let em = error_msg.clone();
                                    tokio::spawn(async move {
                                        if let Err(e) = connector.notify_task_failed(&pn, &dn, &tt, &tid, &em).await {
                                            tracing::warn!(error = %e, "Discord failure notification failed");
                                        }
                                    });
                                }
                            }
                            _ => {}
                        }
                    }
                }

                // Smart auto-retry if configured
                if task.can_auto_retry() {
                    // Get learning-based retry strategy
                    let retry_strategy = self.learning.suggest_retry_strategy(
                        project_id,
                        dept_id,
                        &agent_id,
                        &task.description,
                        &e.to_string(),
                        &fail_result.files_changed,
                    ).await;
                    let retry_ctx = RetryContext {
                        previous_error: e.to_string(),
                        previous_files_changed: fail_result.files_changed.clone(),
                        attempt: task.retry_count + 2, // next attempt (1-indexed)
                        max_attempts: task.max_retries + 1,
                        retry_strategy: Some(retry_strategy),
                    };
                    task.retry_count += 1;
                    task.retry_context = Some(retry_ctx);
                    task.status = TaskStatus::Queued;
                    task.started_at = None;
                    task.completed_at = None;
                    task_store.save_task(&task).await?;

                    let delay = task.next_retry_delay();
                    let next_retry_ms = delay.as_millis() as u64;

                    // Broadcast task:retrying via WebSocket
                    let ws_retrying = serde_json::json!({
                        "type": "task:retrying",
                        "projectId": project_id,
                        "departmentId": dept_id,
                        "taskId": task_id,
                        "retryCount": task.retry_count,
                        "maxRetries": task.max_retries,
                        "nextRetryMs": next_retry_ms,
                        "previousError": e.to_string(),
                    });
                    let _ = self.ws_tx.send(ws_retrying.to_string());

                    tracing::info!(
                        task_id = %task_id,
                        retry_count = task.retry_count,
                        max_retries = task.max_retries,
                        next_retry_ms = next_retry_ms,
                        "task auto-retrying after failure"
                    );

                    // Re-enqueue after delay (async)
                    let scheduler = self.scheduler.clone();
                    let dept_id_owned = dept_id.to_string();
                    let task_id_owned = task_id.clone();
                    let priority = task.priority.clone();
                    let created_at = task.created_at;
                    tokio::spawn(async move {
                        tokio::time::sleep(delay).await;
                        scheduler
                            .enqueue(&dept_id_owned, &task_id_owned, priority, created_at)
                            .await;
                    });

                    // Return Ok(None) since we're retrying, not a terminal failure
                    return Ok(None);
                }

                // E-1: Escalation check before terminal failure
                if let Ok(Some(proj)) = self.project_store().get_project(project_id).await {
                    let esc = &proj.settings.escalation_policy;
                    if esc.enabled {
                        // Escalation option 1: retry with higher-tier model
                        if let Some(ref esc_model) = esc.escalation_model_tier {
                            let esc_task_id = Uuid::new_v4().to_string();
                            let esc_task = Task {
                                id: esc_task_id.clone(),
                                project_id: project_id.to_string(),
                                department_id: dept_id.to_string(),
                                proposal_id: None,
                                assigned_agent_id: agent_id.clone(),
                                title: format!("[Escalated] {}", task.title),
                                description: format!(
                                    "ESCALATED TASK (original: {}, retries exhausted, error: {})\n\n{}",
                                    task_id, e, task.description
                                ),
                                status: TaskStatus::Queued,
                                priority: TaskPriority::Critical,
                                result: None,
                                created_at: Utc::now(),
                                started_at: None,
                                completed_at: None,
                                retry_count: 0,
                                max_retries: 1,
                                retry_context: None,
                                interactions: vec![],
                                continuation_count: 0,
                                tags: vec!["escalated".to_string(), format!("original:{}", task_id)],
                                category: task.category.clone(),
                                depends_on: vec![],
                                blocked_reason: None,
                                blocked_at: None,
                                block_timeout_minutes: 60,
                            };
                            let _ = task_store.save_task(&esc_task).await;
                            self.scheduler
                                .enqueue(dept_id, &esc_task_id, TaskPriority::Critical, Utc::now())
                                .await;

                            // Record routing audit
                            {
                                use crate::infrastructure::routing_audit::{RoutingDecision, RoutingReason};
                                let decision = RoutingDecision {
                                    task_id: esc_task_id.clone(),
                                    department_id: dept_id.to_string(),
                                    timestamp: Utc::now(),
                                    difficulty_level: difficulty.level.to_string(),
                                    selected_model: esc_model.clone(),
                                    selection_reason: RoutingReason::Escalation {
                                        original_task_id: task_id.clone(),
                                        escalation_tier: esc_model.clone(),
                                    },
                                    candidates: vec![],
                                };
                                let _ = crate::infrastructure::routing_audit::record_decision(
                                    &self.base_dir, project_id, &decision,
                                ).await;
                            }

                            let _ = self.ws_tx.send(serde_json::json!({
                                "type": "task:escalated",
                                "projectId": project_id,
                                "departmentId": dept_id,
                                "originalTaskId": task_id,
                                "escalatedTaskId": esc_task_id,
                                "escalationModel": esc_model,
                            }).to_string());

                            tracing::info!(
                                original_task = %task_id,
                                escalated_task = %esc_task_id,
                                model = %esc_model,
                                "Task escalated to higher-tier model"
                            );
                        }

                        // Escalation option 2: cross-department escalation
                        if esc.cross_department_escalation {
                            if let Some(ref target_dept) = esc.target_department_id {
                                // Create a task in the target department
                                let cross_task_id = Uuid::new_v4().to_string();
                                let cross_task = Task {
                                    id: cross_task_id.clone(),
                                    project_id: project_id.to_string(),
                                    department_id: target_dept.clone(),
                                    proposal_id: None,
                                    assigned_agent_id: String::new(), // Will be assigned by scheduler
                                    title: format!("[Cross-Dept Escalation] {}", task.title),
                                    description: format!(
                                        "Cross-department escalation from dept {} (original: {}, error: {})\n\n{}",
                                        dept_id, task_id, e, task.description
                                    ),
                                    status: TaskStatus::Queued,
                                    priority: TaskPriority::High,
                                    result: None,
                                    created_at: Utc::now(),
                                    started_at: None,
                                    completed_at: None,
                                    retry_count: 0,
                                    max_retries: 2,
                                    retry_context: None,
                                    interactions: vec![],
                                    continuation_count: 0,
                                    tags: vec![
                                        "cross-dept-escalation".to_string(),
                                        format!("original:{}", task_id),
                                        format!("source-dept:{}", dept_id),
                                    ],
                                    category: task.category.clone(),
                                    depends_on: vec![],
                                    blocked_reason: None,
                                    blocked_at: None,
                                    block_timeout_minutes: 120,
                                };
                                let _ = task_store.save_task(&cross_task).await;
                                self.scheduler
                                    .enqueue(target_dept, &cross_task_id, TaskPriority::High, Utc::now())
                                    .await;

                                let _ = self.ws_tx.send(serde_json::json!({
                                    "type": "task:cross_dept_escalated",
                                    "projectId": project_id,
                                    "sourceDepartmentId": dept_id,
                                    "targetDepartmentId": target_dept,
                                    "originalTaskId": task_id,
                                    "escalatedTaskId": cross_task_id,
                                }).to_string());

                                tracing::info!(
                                    original_task = %task_id,
                                    escalated_task = %cross_task_id,
                                    target_dept = %target_dept,
                                    "Task escalated to cross-department"
                                );
                            }
                        }
                    }
                }

                // Terminal failure — no more retries
                task.status = TaskStatus::Failed;
                task.completed_at = Some(Utc::now());
                task_store.save_task(&task).await?;

                // Record timeline: TaskFailed
                let _ = crate::infrastructure::timeline_recorder::record_event(
                    &self.base_dir, project_id, dept_id, &task_id,
                    &crate::infrastructure::timeline_recorder::TimelineEvent {
                        event_type: crate::infrastructure::timeline_recorder::TimelineEventType::TaskFailed,
                        timestamp: Utc::now(),
                        detail: e.to_string(),
                        metadata: None,
                    },
                ).await;

                // Record cost for failed task
                let model_used = model_override.as_deref().unwrap_or("default");
                let tokens_in = http_provider::estimate_tokens(&task.description);
                let cost_usd = http_provider::estimate_cost(model_used, tokens_in, 0);
                let failed_cost_record = CostRecord {
                    task_id: task_id.clone(),
                    department_id: dept_id.to_string(),
                    agent_id: agent_id.clone(),
                    model_id: model_used.to_string(),
                    tokens_in,
                    tokens_out: 0,
                    cost_usd,
                    latency_ms: duration_sec * 1000,
                    timestamp: Utc::now(),
                    difficulty_level: Some(difficulty.level.to_string()),
                    quality_score: Some(
                        crate::application::usecases::task_execution::quality_scorer::score_output(
                            &task.description, &e.to_string(), difficulty.score,
                        ).0.min(0.3)
                    ),
                };
                if let Err(ce) = self.cost_tracker.record(project_id, &failed_cost_record).await {
                    tracing::warn!(error = %ce, "Failed to record cost for failed task");
                }

                // D-12: Circuit breaker — record failure
                {
                    let provider_name = format!("{:?}", agent.agent_type).to_lowercase();
                    self.health_checker.record_failure(&provider_name).await;
                    if self.health_checker.is_circuit_open(&provider_name).await {
                        let ws_circuit = serde_json::json!({
                            "type": "provider:circuit_open",
                            "projectId": project_id,
                            "providerName": provider_name,
                        });
                        let _ = self.ws_tx.send(ws_circuit.to_string());
                    }
                }

                tracing::error!(
                    task_id = %task_id,
                    error = %e,
                    "task execution failed"
                );

                // Broadcast task:failed via WebSocket
                let ws_failed = serde_json::json!({
                    "type": "task:failed",
                    "projectId": project_id,
                    "departmentId": dept_id,
                    "taskId": task_id,
                    "agentId": agent_id,
                    "error": e.to_string(),
                });
                let _ = self.ws_tx.send(ws_failed.to_string());

                Err(e)
            }
        }
    }

    /// Approve a proposal and create tasks for each target department.
    pub async fn approve_proposal(
        &self,
        project_id: &str,
        proposal_id: &str,
        comment: Option<String>,
    ) -> Result<Vec<Task>> {
        let proposal_store = self.proposal_store();
        let mut proposal = proposal_store
            .get_proposal(project_id, proposal_id)
            .await?
            .with_context(|| format!("proposal not found: {proposal_id}"))?;

        proposal.status = ProposalStatus::Approved;
        proposal.reviewed_at = Some(Utc::now());
        proposal.user_comment = comment.clone();
        proposal_store.save_proposal(&proposal).await?;

        let mut created_tasks = Vec::new();
        let agent_store = self.agent_store();
        let dept_store = self.department_store();

        for target_dept_id in &proposal.target_department_ids {
            // Find departments to get their agents
            let dept = match dept_store
                .get_department(project_id, target_dept_id)
                .await?
            {
                Some(d) => d,
                None => {
                    tracing::warn!(
                        dept_id = %target_dept_id,
                        "target department not found for approved proposal"
                    );
                    continue;
                }
            };

            let agents = agent_store
                .list_agents(project_id, &dept.id)
                .await
                .unwrap_or_default();
            // D-12: Smart agent selection
            let profiles = self.learning.get_agent_profiles(project_id, &dept.id).await;
            let available_agent_id = self
                .scheduler
                .select_best_agent(&agents, &profiles, None)
                .await
                .or_else(|| agents.first().map(|a| a.id.clone()));

            let assigned_agent_id = match available_agent_id {
                Some(id) => id,
                None => {
                    tracing::warn!(
                        dept_id = %target_dept_id,
                        "no agents in target department for approved proposal"
                    );
                    continue;
                }
            };

            let task_description = if let Some(ref c) = comment {
                format!(
                    "Reason: {}\n\nReviewer comment: {}\n\nOriginal description: {}",
                    proposal.reason, c, proposal.description,
                )
            } else {
                format!(
                    "Reason: {}\n\nOriginal description: {}",
                    proposal.reason, proposal.description,
                )
            };

            // Map impact to task priority
            let priority = match &proposal.estimated_impact {
                Impact::Critical => TaskPriority::Critical,
                Impact::High => TaskPriority::High,
                Impact::Medium => TaskPriority::Normal,
                Impact::Low => TaskPriority::Low,
            };

            let now = Utc::now();
            let task_title = format!("[Proposal] {}", proposal.title);
            let resolved_category = infer_task_category(&task_title, &task_description);
            let task = Task {
                id: Uuid::new_v4().to_string(),
                project_id: project_id.to_string(),
                department_id: target_dept_id.clone(),
                proposal_id: Some(proposal_id.to_string()),
                assigned_agent_id,
                title: task_title,
                description: task_description,
                status: TaskStatus::Queued,
                priority: priority.clone(),
                result: None,
                created_at: now,
                started_at: None,
                completed_at: None,
                retry_count: 0,
                max_retries: 0,
                retry_context: None,
                interactions: vec![],
                continuation_count: 0,
                tags: vec![],
                category: resolved_category,
                depends_on: vec![],
                blocked_reason: None,
                blocked_at: None,
                block_timeout_minutes: 60,
            };

            self.task_store().save_task(&task).await?;
            self.scheduler
                .enqueue(target_dept_id, &task.id, priority, now)
                .await;
            created_tasks.push(task);
        }

        tracing::info!(
            proposal_id = %proposal_id,
            tasks_created = created_tasks.len(),
            "proposal approved, tasks created"
        );

        // Record autonomy audit for manual approval
        {
            let project = self.project_store().get_project(project_id).await.ok().flatten();
            let autonomy = project.as_ref().map(|p| p.settings.autonomy_level).unwrap_or(0);
            let audit_decision = crate::infrastructure::autonomy_audit::AutonomyDecision {
                id: Uuid::new_v4().to_string(),
                project_id: project_id.to_string(),
                timestamp: Utc::now(),
                decision_type: crate::infrastructure::autonomy_audit::AutonomyDecisionType::ProposalManualApproval {
                    proposal_id: proposal_id.to_string(),
                    user_comment: comment,
                },
                autonomy_level: autonomy,
                outcome: crate::infrastructure::autonomy_audit::AutonomyOutcome::Success,
            };
            if let Err(e) = crate::infrastructure::autonomy_audit::record_decision(
                &self.base_dir, project_id, &audit_decision,
            ).await {
                tracing::warn!(error = %e, "Failed to record autonomy audit for manual approval");
            }
        }

        Ok(created_tasks)
    }

    /// Reject a proposal.
    pub async fn reject_proposal(&self, project_id: &str, proposal_id: &str) -> Result<()> {
        let proposal_store = self.proposal_store();
        let mut proposal = proposal_store
            .get_proposal(project_id, proposal_id)
            .await?
            .with_context(|| format!("proposal not found: {proposal_id}"))?;

        proposal.status = ProposalStatus::Rejected;
        proposal.reviewed_at = Some(Utc::now());
        proposal_store.save_proposal(&proposal).await?;

        // Record autonomy audit for manual rejection
        {
            let project = self.project_store().get_project(project_id).await.ok().flatten();
            let autonomy = project.as_ref().map(|p| p.settings.autonomy_level).unwrap_or(0);
            let audit_decision = crate::infrastructure::autonomy_audit::AutonomyDecision {
                id: Uuid::new_v4().to_string(),
                project_id: project_id.to_string(),
                timestamp: Utc::now(),
                decision_type: crate::infrastructure::autonomy_audit::AutonomyDecisionType::ProposalManualRejection {
                    proposal_id: proposal_id.to_string(),
                    user_comment: None,
                },
                autonomy_level: autonomy,
                outcome: crate::infrastructure::autonomy_audit::AutonomyOutcome::Success,
            };
            if let Err(e) = crate::infrastructure::autonomy_audit::record_decision(
                &self.base_dir, project_id, &audit_decision,
            ).await {
                tracing::warn!(error = %e, "Failed to record autonomy audit for rejection");
            }
        }

        tracing::info!(proposal_id = %proposal_id, "proposal rejected");
        Ok(())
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
                let selected_id = self.scheduler.select_best_agent(&agents, &profiles, None).await;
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
                    if let Some((idx, plan)) =
                        plans.iter().enumerate().find(|(_, p)| p.department_id == dept.id)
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
                        let _ = self
                            .task_store()
                            .save_task(task)
                            .await;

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
        let lower = message.to_ascii_lowercase();

        // Category keyword map
        let category_keywords: &[(&str, &[&str])] = &[
            (
                "backend",
                &[
                    "api",
                    "server",
                    "database",
                    "db",
                    "backend",
                    "rest",
                    "endpoint",
                    "migration",
                    "schema",
                    "sql",
                    "rust",
                    "python",
                    "java",
                    "go",
                    "node",
                ],
            ),
            (
                "frontend",
                &[
                    "ui",
                    "frontend",
                    "button",
                    "page",
                    "component",
                    "css",
                    "style",
                    "layout",
                    "react",
                    "vue",
                    "angular",
                    "html",
                    "ux",
                ],
            ),
            (
                "mobile",
                &[
                    "mobile",
                    "ios",
                    "android",
                    "app",
                    "swift",
                    "kotlin",
                    "flutter",
                    "react native",
                ],
            ),
            (
                "ml",
                &[
                    "ml",
                    "ai",
                    "model",
                    "training",
                    "dataset",
                    "neural",
                    "prediction",
                    "machine learning",
                    "deep learning",
                    "nlp",
                    "llm",
                ],
            ),
            (
                "devops",
                &[
                    "deploy",
                    "ci",
                    "cd",
                    "docker",
                    "kubernetes",
                    "k8s",
                    "pipeline",
                    "infra",
                    "terraform",
                    "aws",
                    "cloud",
                    "devops",
                    "monitoring",
                ],
            ),
            (
                "qa",
                &[
                    "test",
                    "qa",
                    "quality",
                    "bug",
                    "regression",
                    "e2e",
                    "integration test",
                    "unit test",
                    "coverage",
                ],
            ),
            (
                "design",
                &[
                    "design",
                    "figma",
                    "mockup",
                    "wireframe",
                    "prototype",
                    "typography",
                    "color",
                    "icon",
                    "illustration",
                ],
            ),
            (
                "finance",
                &[
                    "finance",
                    "budget",
                    "cost",
                    "revenue",
                    "invoice",
                    "payment",
                    "accounting",
                    "billing",
                ],
            ),
            (
                "business",
                &[
                    "business",
                    "strategy",
                    "market",
                    "growth",
                    "analytics",
                    "kpi",
                    "metric",
                    "roadmap",
                    "planning",
                ],
            ),
            (
                "marketing",
                &[
                    "marketing",
                    "campaign",
                    "seo",
                    "content",
                    "social media",
                    "brand",
                    "email",
                    "promotion",
                ],
            ),
            (
                "legal",
                &[
                    "legal",
                    "compliance",
                    "regulation",
                    "contract",
                    "license",
                    "privacy",
                    "gdpr",
                    "terms",
                ],
            ),
            (
                "hr",
                &[
                    "hr",
                    "hiring",
                    "recruit",
                    "onboarding",
                    "team",
                    "culture",
                    "performance review",
                ],
            ),
        ];

        let mut scored: Vec<(usize, &Department)> = Vec::new();

        for dept in departments {
            let cat_str = dept.category.to_string().to_ascii_lowercase();

            // Score by category keyword matches
            let mut score: usize = 0;
            for (cat, keywords) in category_keywords {
                if cat_str == *cat {
                    for kw in *keywords {
                        if lower.contains(kw) {
                            score += 1;
                        }
                    }
                }
            }

            // Also check department name
            let dept_name_lower = dept.name.to_ascii_lowercase();
            if lower.contains(&dept_name_lower) || dept_name_lower.contains(&lower) {
                score += 3;
            }

            // Check individual words from dept name
            for word in dept_name_lower.split_whitespace() {
                if word.len() > 2 && lower.contains(word) {
                    score += 1;
                }
            }

            // Check description if present
            if let Some(ref desc) = dept.description {
                let desc_lower = desc.to_ascii_lowercase();
                for word in lower.split_whitespace() {
                    if word.len() > 3 && desc_lower.contains(word) {
                        score += 1;
                    }
                }
            }

            if score > 0 {
                scored.push((score, dept));
            }
        }

        if scored.is_empty() {
            return Vec::new();
        }

        // Sort by score descending, take top matches
        scored.sort_by(|a, b| b.0.cmp(&a.0));

        // Take departments with the highest score (or top 3 if multiple high-scorers)
        let max_score = scored[0].0;
        scored
            .into_iter()
            .filter(|(s, _)| *s >= max_score / 2) // include if at least half the top score
            .take(3)
            .map(|(_, dept)| dept.clone())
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
        // Build the department list for the prompt
        let dept_list: String = departments
            .iter()
            .map(|d| {
                let desc = d.description.as_deref().unwrap_or("(no description)");
                format!(
                    "- id: \"{}\", name: \"{}\", category: \"{}\", description: \"{}\"",
                    d.id, d.name, d.category, desc
                )
            })
            .collect::<Vec<_>>()
            .join("\n");

        let prompt = format!(
            r#"You are an orchestrator for a virtual AI company. Analyze the user's request and decide which departments should handle it. Break the request into specific sub-tasks per department.

Available departments:
{dept_list}

User request: "{message}"

Respond ONLY with valid JSON (no markdown, no explanation outside JSON):
{{
  "tasks": [
    {{
      "department_id": "<department id from the list>",
      "title": "<concise task title>",
      "description": "<detailed task description for the assigned agent>",
      "depends_on_index": null
    }}
  ],
  "reasoning": "<brief explanation of your routing decision>"
}}

Rules:
- Only use department IDs from the list above.
- Create 1 task per relevant department (not all departments, only those needed).
- Task titles should be concise (under 80 chars).
- Task descriptions should be actionable and specific.
- If the request is ambiguous, route to the most likely department.
- If tasks have a sequential dependency (e.g. "first do X, then Y"), set depends_on_index to the 0-based index of the prerequisite task in the tasks array. Leave null for independent tasks."#,
        );

        let binary = match agent_type {
            AgentType::Claude => "claude",
            AgentType::Codex => "codex",
            AgentType::Gemini => "gemini",
        };

        let mut args: Vec<String> = vec!["-p".to_string()];

        // Add model override if specified
        if let Some(model) = model_override {
            match agent_type {
                AgentType::Claude => {
                    args.push("--model".to_string());
                    args.push(model.to_string());
                }
                AgentType::Gemini => {
                    args.push("--model".to_string());
                    args.push(model.to_string());
                }
                AgentType::Codex => {
                    args.push("--model".to_string());
                    args.push(model.to_string());
                }
            }
        }

        args.push(prompt);

        tracing::info!(
            binary = binary,
            agent_type = %agent_type,
            "Spawning AI orchestrator to analyze intent"
        );

        let output = tokio::process::Command::new(binary)
            .args(&args)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .output()
            .await
            .with_context(|| format!("failed to spawn orchestrator binary: {binary}"))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            bail!(
                "orchestrator process failed (exit {}): {}",
                output.status,
                stderr.chars().take(500).collect::<String>()
            );
        }

        let stdout = String::from_utf8_lossy(&output.stdout);

        // Extract JSON from response (handle possible markdown code fences)
        let json_str = extract_json_from_response(&stdout)
            .with_context(|| "failed to extract JSON from orchestrator response")?;

        let result: OrchestratorResult = serde_json::from_str(&json_str).with_context(|| {
            format!(
                "failed to parse orchestrator JSON: {}",
                json_str.chars().take(300).collect::<String>()
            )
        })?;

        tracing::info!(
            tasks = result.tasks.len(),
            reasoning = %result.reasoning,
            "AI orchestrator routing complete"
        );

        Ok(result)
    }

    /// Get the orchestrator configuration for a project.
    pub async fn get_orchestrator_config(&self, project_id: &str) -> Result<OrchestratorConfig> {
        let project = self
            .project_store()
            .get_project(project_id)
            .await?
            .with_context(|| format!("project not found: {project_id}"))?;
        Ok(project.settings.orchestrator)
    }

    /// Update the orchestrator configuration for a project.
    pub async fn update_orchestrator_config(
        &self,
        project_id: &str,
        enabled: Option<bool>,
        agent_type: Option<&str>,
        model_override: Option<&str>,
    ) -> Result<OrchestratorConfig> {
        let store = self.project_store();
        let mut project = store
            .get_project(project_id)
            .await?
            .with_context(|| format!("project not found: {project_id}"))?;

        if let Some(e) = enabled {
            project.settings.orchestrator.enabled = e;
        }
        if let Some(at) = agent_type {
            project.settings.orchestrator.agent_type =
                at.parse::<AgentType>().map_err(|e| anyhow::anyhow!(e))?;
        }
        if let Some(m) = model_override {
            project.settings.orchestrator.model_override = if m.is_empty() {
                None
            } else {
                Some(m.to_string())
            };
        }

        project.updated_at = Utc::now();
        store.save_project(&project).await?;

        Ok(project.settings.orchestrator)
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

        let mut total_active_tasks: u32 = 0;
        let mut total_tasks: u32 = 0;
        let mut failed_tasks: u32 = 0;
        let mut completed_tasks: u32 = 0;
        let mut total_agents: u32 = 0;
        let mut working_agents: u32 = 0;
        let mut dept_data_list = Vec::with_capacity(departments.len());
        let mut dept_analytics_list = Vec::with_capacity(departments.len());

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

            let active = tasks
                .iter()
                .filter(|t| t.status == TaskStatus::Running || t.status == TaskStatus::Queued)
                .count() as u32;
            total_active_tasks += active;
            let dept_total = tasks.len() as u32;
            total_tasks += dept_total;
            let dept_failed = tasks
                .iter()
                .filter(|t| t.status == TaskStatus::Failed)
                .count() as u32;
            failed_tasks += dept_failed;
            let dept_completed = tasks
                .iter()
                .filter(|t| t.status == TaskStatus::Completed)
                .count() as u32;
            completed_tasks += dept_completed;

            let running_agent_ids: std::collections::HashSet<&str> = tasks
                .iter()
                .filter(|t| t.status == TaskStatus::Running)
                .map(|t| t.assigned_agent_id.as_str())
                .collect();
            working_agents += running_agent_ids.len() as u32;
            total_agents += agents.len() as u32;

            // Compute per-department analytics
            let finished = dept_completed + dept_failed;
            let dept_success_rate = if finished > 0 {
                (dept_completed as f64 / finished as f64) * 100.0
            } else {
                0.0
            };
            let completed_durations: Vec<u64> = tasks
                .iter()
                .filter(|t| t.status == TaskStatus::Completed)
                .filter_map(|t| t.result.as_ref().map(|r| r.duration_sec))
                .collect();
            let avg_duration = if completed_durations.is_empty() {
                0
            } else {
                completed_durations.iter().sum::<u64>() / completed_durations.len() as u64
            };

            dept_analytics_list.push(crate::application::dto::project::DepartmentAnalytics {
                department_id: dept.id.clone(),
                department_name: dept.name.clone(),
                total_tasks: dept_total,
                completed: dept_completed,
                failed: dept_failed,
                success_rate: dept_success_rate,
                avg_duration_sec: avg_duration,
            });

            dept_data_list.push(DepartmentData {
                department: dept.clone(),
                agents,
                active_tasks: active,
            });
        }

        let pending_proposals = self
            .proposal_store()
            .list_pending_proposals(project_id)
            .await
            .unwrap_or_default()
            .len() as u32;

        let finished_total = completed_tasks + failed_tasks;
        let success_rate = if finished_total > 0 {
            (completed_tasks as f64 / finished_total as f64) * 100.0
        } else {
            0.0
        };

        Ok(DashboardData {
            project_id: project.id,
            project_name: project.name,
            settings: project.settings,
            departments: dept_data_list,
            pending_proposals,
            active_tasks: total_active_tasks,
            total_tasks,
            failed_tasks,
            total_agents,
            working_agents,
            success_rate,
            department_analytics: dept_analytics_list,
        })
    }

    // -- Comms helpers -----------------------------------------------------

    fn comms_root(&self, project_id: &str) -> PathBuf {
        self.base_dir
            .join("projects")
            .join(project_id)
            .join("comms")
    }

    /// Ensure comms directory structure exists for all departments.
    async fn ensure_comms_dirs(&self, project_id: &str, dept_slugs: &[String]) {
        let root = self.comms_root(project_id);
        let _ = tokio::fs::create_dir_all(root.join("board")).await;
        let _ = tokio::fs::create_dir_all(root.join("archive")).await;

        for slug in dept_slugs {
            let node = root.join("nodes").join(slug);
            for sub in &["share", "propose", "suggest", "received"] {
                let _ = tokio::fs::create_dir_all(node.join(sub)).await;
            }
        }

        // Write/refresh GUIDE.md
        let guide_content = guide::generate_guide(dept_slugs);
        let _ = tokio::fs::write(root.join("GUIDE.md"), guide_content).await;
    }

    /// After a task completes, scan the department's comms outbox,
    /// route proposals, create domain entities, and archive processed files.
    async fn process_comms_messages(&self, project_id: &str, dept_id: &str, dept: &Department) {
        let root = self.comms_root(project_id);
        let dept_slug = router::slugify(&dept.name);
        let node_dir = root.join("nodes").join(&dept_slug);

        // 1. Scan outbox
        let messages = match scanner::scan_department_outbox(&node_dir).await {
            Ok(msgs) => msgs,
            Err(e) => {
                tracing::debug!(
                    dept = %dept.name,
                    error = %e,
                    "no comms to process"
                );
                return;
            }
        };

        if messages.is_empty() {
            return;
        }

        tracing::info!(
            dept = %dept.name,
            count = messages.len(),
            "processing comms messages"
        );

        // 2. Create domain entities for each message
        let context_store = self.context_store();
        let proposal_store = self.proposal_store();

        for msg in &messages {
            match msg.message_type {
                scanner::CommsType::Share => {
                    let ctx = SharedContext {
                        id: Uuid::new_v4().to_string(),
                        project_id: project_id.to_string(),
                        source_department_id: dept_id.to_string(),
                        context_type: ContextType::Custom("comms-share".into()),
                        title: msg.title.clone(),
                        content: msg.content.clone(),
                        relevant_files: vec![],
                        created_at: Utc::now(),
                        consumed_by: vec![],
                    };
                    if let Err(e) = context_store.save_context(&ctx).await {
                        tracing::error!(error = %e, "failed to save comms SharedContext");
                    }
                }
                scanner::CommsType::Propose => {
                    // Resolve target dept IDs
                    let all_depts = self
                        .department_store()
                        .list_departments(project_id)
                        .await
                        .unwrap_or_default();
                    let target_ids: Vec<String> = msg
                        .targets
                        .iter()
                        .filter_map(|name| {
                            all_depts
                                .iter()
                                .find(|d| router::slugify(&d.name) == router::slugify(name))
                                .map(|d| d.id.clone())
                        })
                        .collect();

                    let impact = match msg.impact {
                        scanner::CommsImpact::Low => Impact::Low,
                        scanner::CommsImpact::Medium => Impact::Medium,
                        scanner::CommsImpact::High => Impact::High,
                    };

                    let proposal = Proposal {
                        id: Uuid::new_v4().to_string(),
                        project_id: project_id.to_string(),
                        source_department_id: dept_id.to_string(),
                        source_agent_id: String::new(),
                        target_department_ids: target_ids,
                        title: msg.title.clone(),
                        description: msg.content.clone(),
                        reason: format!("Auto-generated from comms by {}", dept.name),
                        estimated_impact: impact.clone(),
                        status: ProposalStatus::Pending,
                        user_comment: None,
                        created_at: Utc::now(),
                        reviewed_at: None,
                    };
                    if let Err(e) = proposal_store.save_proposal(&proposal).await {
                        tracing::error!(error = %e, "failed to save comms Proposal");
                    } else {
                        // Broadcast proposal:created
                        let ws_msg = serde_json::json!({
                            "type": "proposal:created",
                            "proposal": proposal,
                        });
                        let _ = self.ws_tx.send(ws_msg.to_string());

                        // Auto-approve based on autonomy level
                        let project = self
                            .project_store()
                            .get_project(project_id)
                            .await
                            .ok()
                            .flatten();
                        if let Some(project) = project {
                            let autonomy = project.settings.autonomy_level;
                            let auto_flag = project.settings.auto_approve_proposals;
                            let risk =
                                crate::domain::project::proposal::calculate_risk_score(&proposal);
                            let threshold = project.settings.risk_score_threshold;
                            if risk > threshold {
                                tracing::info!(
                                    proposal_id = %proposal.id,
                                    risk = risk,
                                    threshold = threshold,
                                    "proposal held for review: risk score exceeds threshold"
                                );
                            } else if auto_flag || impact.should_auto_approve(autonomy) {
                                let comment = if auto_flag {
                                    "Auto-approved by auto_approve_proposals setting".to_string()
                                } else {
                                    format!("Auto-approved by autonomy policy (level {})", autonomy)
                                };
                                let approve_outcome = match self
                                    .approve_proposal(project_id, &proposal.id, Some(comment))
                                    .await
                                {
                                    Ok(tasks) => {
                                        tracing::info!(
                                            proposal_id = %proposal.id,
                                            tasks = tasks.len(),
                                            "proposal auto-approved"
                                        );
                                        crate::infrastructure::autonomy_audit::AutonomyOutcome::Success
                                    }
                                    Err(e) => {
                                        tracing::warn!(
                                            error = %e,
                                            "failed to auto-approve proposal"
                                        );
                                        crate::infrastructure::autonomy_audit::AutonomyOutcome::Failed
                                    }
                                };
                                // Record autonomy audit for auto-approval
                                let impact_str = format!("{:?}", impact).to_lowercase();
                                let audit_decision = crate::infrastructure::autonomy_audit::AutonomyDecision {
                                    id: Uuid::new_v4().to_string(),
                                    project_id: project_id.to_string(),
                                    timestamp: Utc::now(),
                                    decision_type: crate::infrastructure::autonomy_audit::AutonomyDecisionType::ProposalAutoApproval {
                                        proposal_id: proposal.id.clone(),
                                        risk_score: risk,
                                        impact: impact_str,
                                    },
                                    autonomy_level: autonomy,
                                    outcome: approve_outcome,
                                };
                                if let Err(e) = crate::infrastructure::autonomy_audit::record_decision(
                                    &self.base_dir, project_id, &audit_decision,
                                ).await {
                                    tracing::warn!(error = %e, "Failed to record autonomy audit for auto-approval");
                                }
                            }
                        }
                    }
                }
                scanner::CommsType::Suggest => {
                    let ctx = SharedContext {
                        id: Uuid::new_v4().to_string(),
                        project_id: project_id.to_string(),
                        source_department_id: dept_id.to_string(),
                        context_type: ContextType::Custom("self-improvement".into()),
                        title: msg.title.clone(),
                        content: msg.content.clone(),
                        relevant_files: vec![],
                        created_at: Utc::now(),
                        consumed_by: vec![],
                    };
                    if let Err(e) = context_store.save_context(&ctx).await {
                        tracing::error!(error = %e, "failed to save comms suggest context");
                    }
                }
            }
        }

        // 3. Route proposals to target departments
        if let Err(e) = router::route_messages(&root, &dept_slug, &messages).await {
            tracing::error!(error = %e, "failed to route comms proposals");
        }

        // 4. Archive processed messages
        match archiver::archive_messages(&root, &dept_slug, &messages).await {
            Ok(count) => {
                if count > 0 {
                    tracing::info!(dept = %dept.name, archived = count, "comms archived");
                }
            }
            Err(e) => tracing::error!(error = %e, "failed to archive comms"),
        }
    }

    // -- Patrol & SharedContext ------------------------------------------

    /// Run patrol analysis on a department, generate improvement proposals,
    /// save them, and broadcast results via WebSocket.
    pub async fn run_patrol(&self, project_id: &str, dept_id: &str) -> Result<PatrolResult> {
        let dept_store = self.department_store();
        let dept = dept_store
            .get_department(project_id, dept_id)
            .await?
            .context("department not found")?;

        let task_store = self.task_store();
        let tasks = task_store.list_tasks(project_id, dept_id).await?;

        let agent_store = self.agent_store();
        let agents = agent_store.list_agents(project_id, dept_id).await?;
        let agent_id = agents.first().map(|a| a.id.as_str()).unwrap_or("system");

        let total_completed = tasks
            .iter()
            .filter(|t| t.status == TaskStatus::Completed)
            .count() as u32;
        let total_failed = tasks
            .iter()
            .filter(|t| t.status == TaskStatus::Failed)
            .count() as u32;

        let suggestions = patrol_analyzer::analyze_department(
            &dept.category,
            &tasks,
            total_completed,
            total_failed,
        );

        let proposal_store = self.proposal_store();
        let existing_proposals = proposal_store.list_proposals(project_id).await?;

        let new_proposals = proposal_generator::generate_proposals_from_patrol(
            project_id,
            dept_id,
            agent_id,
            &suggestions,
            &existing_proposals,
        );

        for proposal in &new_proposals {
            proposal_store.save_proposal(proposal).await?;

            let ws_msg = serde_json::json!({
                "type": "proposal:created",
                "proposal": proposal,
            });
            let _ = self.ws_tx.send(ws_msg.to_string());
        }

        Ok(PatrolResult {
            suggestions_count: suggestions.len(),
            proposals_created: new_proposals.len(),
        })
    }

    /// List all shared contexts for a project.
    pub async fn list_shared_contexts(&self, project_id: &str) -> Result<Vec<SharedContext>> {
        let context_store = self.context_store();
        context_store.list_contexts(project_id).await
    }

    // -- Private helpers ---------------------------------------------------

    /// After a task completes successfully, detect cross-department impacts
    /// and create shared contexts + publish events.
    async fn process_cross_department_impacts(
        &self,
        project_id: &str,
        dept_id: &str,
        dept: &Department,
        result: &TaskResult,
    ) {
        let impacts = impact_detector::detect_impacts(&result.files_changed, &dept.category);
        if impacts.is_empty() {
            return;
        }

        let context_store = self.context_store();

        for impact in impacts {
            let context = SharedContext {
                id: Uuid::new_v4().to_string(),
                project_id: project_id.to_string(),
                source_department_id: dept_id.to_string(),
                context_type: impact.context_type,
                title: format!("{} change in {}", impact.description, dept.name),
                content: impact.description.clone(),
                relevant_files: impact.affected_files,
                created_at: Utc::now(),
                consumed_by: vec![],
            };

            if let Err(e) = context_store.save_context(&context).await {
                tracing::error!(
                    context_id = %context.id,
                    error = %e,
                    "failed to save shared context"
                );
                continue;
            }

            // Publish internal event
            self.event_bus
                .publish(
                    project_id,
                    ProjectEvent::ContextShared {
                        context: context.clone(),
                    },
                )
                .await;

            // Broadcast context:shared to WebSocket
            let ws_msg = serde_json::json!({
                "type": "context:shared",
                "context": context,
            });
            let _ = self.ws_tx.send(ws_msg.to_string());

            // Broadcast impact:detected to WebSocket
            let ws_impact = serde_json::json!({
                "type": "impact:detected",
                "projectId": project_id,
                "sourceDepartmentId": dept_id,
                "description": &context.content,
                "affectedFiles": &context.relevant_files,
            });
            let _ = self.ws_tx.send(ws_impact.to_string());
        }
    }

    // -- Autonomy Metrics ---------------------------------------------------

    /// Gather autonomy metrics for a project.
    pub async fn get_autonomy_metrics(&self, project_id: &str) -> Result<serde_json::Value> {
        let project = self
            .project_store()
            .get_project(project_id)
            .await?
            .context("project not found")?;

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

        // Read autonomy audit decisions for enhanced metrics
        let decisions = crate::infrastructure::autonomy_audit::read_decisions(
            &self.base_dir, project_id, 1000,
        ).await.unwrap_or_default();

        let auto_approved_proposals = decisions.iter().filter(|d| {
            matches!(d.decision_type, crate::infrastructure::autonomy_audit::AutonomyDecisionType::ProposalAutoApproval { .. })
        }).count() as u64;
        let auto_approved_success = decisions.iter().filter(|d| {
            matches!(d.decision_type, crate::infrastructure::autonomy_audit::AutonomyDecisionType::ProposalAutoApproval { .. })
                && matches!(d.outcome, crate::infrastructure::autonomy_audit::AutonomyOutcome::Success)
        }).count() as u64;
        let auto_approved_success_rate = if auto_approved_proposals > 0 {
            auto_approved_success as f64 / auto_approved_proposals as f64
        } else {
            0.0
        };

        let auto_resolved_questions = decisions.iter().filter(|d| {
            matches!(d.decision_type, crate::infrastructure::autonomy_audit::AutonomyDecisionType::QuestionAutoResolved { .. })
        }).count() as u64;
        let auto_resolved_success = decisions.iter().filter(|d| {
            matches!(d.decision_type, crate::infrastructure::autonomy_audit::AutonomyDecisionType::QuestionAutoResolved { .. })
                && matches!(d.outcome, crate::infrastructure::autonomy_audit::AutonomyOutcome::Success)
        }).count() as u64;
        let auto_resolved_success_rate = if auto_resolved_questions > 0 {
            auto_resolved_success as f64 / auto_resolved_questions as f64
        } else {
            0.0
        };

        // Manual overrides (manual approvals/rejections after auto decisions)
        let manual_overrides = decisions.iter().filter(|d| {
            matches!(d.decision_type,
                crate::infrastructure::autonomy_audit::AutonomyDecisionType::ProposalManualApproval { .. }
                | crate::infrastructure::autonomy_audit::AutonomyDecisionType::ProposalManualRejection { .. }
            )
        }).count() as u64;
        let total_decisions = decisions.len() as u64;
        let override_rate = if total_decisions > 0 {
            manual_overrides as f64 / total_decisions as f64 * 100.0
        } else {
            0.0
        };

        // Compute readiness factors
        let task_sr_pct = success_rate * 100.0;
        let task_sr_met = task_sr_pct >= 80.0;
        let auto_approval_pct = auto_approved_success_rate * 100.0;
        let auto_approval_met = auto_approval_pct >= 90.0;
        let auto_resolve_pct = auto_resolved_success_rate * 100.0;
        let auto_resolve_met = auto_resolve_pct >= 85.0;
        let override_met = override_rate <= 5.0;

        let factors_met = [task_sr_met, auto_approval_met, auto_resolve_met, override_met]
            .iter()
            .filter(|&&x| x)
            .count();
        let autonomy_readiness_score = (factors_met as f64 / 4.0) * 100.0;

        Ok(serde_json::json!({
            "project_id": project_id,
            "autonomy_level": project.settings.autonomy_level,
            "total_tasks": total_tasks,
            "completed_tasks": completed_tasks,
            "failed_tasks": failed_tasks,
            "auto_executed_tasks": auto_executed,
            "success_rate": success_rate,
            "department_count": departments.len(),
            "model_routing_rules": project.settings.model_routing.len(),
            "auto_execution_categories": project.settings.auto_execution_policy.allowed_categories,
            "auto_approved_proposals": auto_approved_proposals,
            "auto_approved_success_rate": auto_approved_success_rate,
            "auto_resolved_questions": auto_resolved_questions,
            "auto_resolved_success_rate": auto_resolved_success_rate,
            "autonomy_readiness_score": autonomy_readiness_score,
            "readiness_factors": {
                "task_success_rate": { "value": task_sr_pct, "target": 80, "met": task_sr_met },
                "auto_approval_accuracy": { "value": auto_approval_pct, "target": 90, "met": auto_approval_met },
                "auto_resolve_accuracy": { "value": auto_resolve_pct, "target": 85, "met": auto_resolve_met },
                "low_override_rate": { "value": override_rate, "target": 5, "met": override_met },
            },
        }))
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

                            let category =
                                crate::infrastructure::project_service::infer_task_category(
                                    &title,
                                    &description,
                                );

                            match svc
                                .submit_task_with_priority(
                                    &project_id,
                                    &dept_id,
                                    title.clone(),
                                    description,
                                    &agent_id,
                                    None,
                                    TaskPriority::Normal,
                                    1,
                                    tags,
                                    category,
                                    vec![],
                                )
                                .await
                            {
                                Ok(task) => {
                                    seen.insert(issue.number);
                                    tracing::info!(
                                        issue = issue.number,
                                        task_id = %task.id,
                                        dept_id = %dept_id,
                                        "Created task from GitHub issue"
                                    );

                                    // Comment on the issue
                                    let comment = format!(
                                        "🤖 Task created: `{}` in department `{}`\nTask ID: `{}`",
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

    #[tokio::test]
    async fn create_project_and_retrieve_dashboard() {
        let tmp = tempfile::tempdir().unwrap();
        let service = ProjectService::new(tmp.path().to_path_buf());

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
        let service = ProjectService::new(tmp.path().to_path_buf());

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
        let service = ProjectService::new(tmp.path().to_path_buf());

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
        let service = ProjectService::new(tmp.path().to_path_buf());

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
        let service = Arc::new(ProjectService::new(tmp.path().to_path_buf()));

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
        let service = ProjectService::new(tmp.path().to_path_buf());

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
        let service = ProjectService::new(tmp.path().to_path_buf());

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
        let service = ProjectService::new(tmp.path().to_path_buf());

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
        ProjectService::new(PathBuf::from("/tmp/test-agent-company"))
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
