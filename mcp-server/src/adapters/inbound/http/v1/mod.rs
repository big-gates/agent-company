use std::path::PathBuf;

use axum::{
    Json, Router,
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post},
};
use chrono::Utc;
use serde::Deserialize;
use serde_json::json;
use tracing::error;

use crate::infrastructure::cost_tracker::CostTracker;
use crate::{
    adapters::outbound::persistence::{
        agent_store::AgentStore, department_store::DepartmentStore, project_store::ProjectStore,
        proposal_store::ProposalStore, task_store::TaskStore,
        workflow_template_store::WorkflowTemplateStore,
    },
    application::dto::project::{
        AgentListResponse, AgentOverviewDto, AgentResponse, AgentWorkloadEntry, AlertListResponse,
        AlertsQuery, ApproveProposalRequest, ApproveProposalResponse, ChatRequest, ChatResponse,
        CommsListResponse, CreateAgentRequest, CreateDepartmentRequest, CreateProjectRequest,
        CreateTaskRequest, CreateWorkflowTemplateRequest, DashboardProjectInfo,
        DashboardSummaryResponse, DeadlockResponse, DepartmentListResponse, DepartmentOverviewDto,
        DepartmentResponse, DepartmentWorkloadResponse, EnrichedTaskDto, ExecuteWorkflowRequest,
        ExecuteWorkflowResponse, HealthReportsQuery, OpportunityListResponse,
        OpportunityScanResponse, OpportunitySignalListResponse, ProjectListResponse,
        ProjectResponse, ProjectStats, ProjectSummary, ProjectTaskListResponse, ProjectTasksQuery,
        ProposalListResponse, TaskAssignment, TaskListResponse, TaskRespondRequest,
        UpdateAgentRequest, UpdateDepartmentRequest, UpdateProjectRequest,
        WorkflowTemplateListResponse,
    },
    domain::project::{
        entities::{AgentRole, AgentType, DepartmentCategory},
        task::{Task, TaskStatus},
    },
    infrastructure::bootstrap::AppState,
};

// ---------------------------------------------------------------------------
// Router
// ---------------------------------------------------------------------------

pub fn router() -> Router<AppState> {
    Router::new()
        .nest("/api/v1/projects", project_routes())
        .nest("/api/v1/system", system_routes())
}

fn system_routes() -> Router<AppState> {
    Router::new()
        .route("/migration/status", get(migration_status))
        .route("/migration/run", post(run_migration))
        .route("/browse-directories", get(browse_directories))
}

fn project_routes() -> Router<AppState> {
    Router::new()
        .route("/", get(list_projects).post(create_project))
        .route(
            "/{project_id}",
            get(get_project).put(update_project).delete(delete_project),
        )
        .nest("/{project_id}/departments", department_routes())
        .route("/{project_id}/tasks", get(list_project_tasks))
        .nest("/{project_id}/proposals", proposal_routes())
        .nest("/{project_id}/suggestions", suggestion_routes())
        .nest("/{project_id}/opportunities", opportunity_routes())
        .nest("/{project_id}/dashboard", dashboard_routes())
        .nest("/{project_id}/learning", learning_routes())
        .route("/{project_id}/execution/start", post(start_execution))
        .route("/{project_id}/execution/status", get(execution_status))
        .route("/{project_id}/chat", post(project_chat))
        .route(
            "/{project_id}/orchestrator",
            get(get_orchestrator_config).patch(update_orchestrator),
        )
        .route("/{project_id}/graph", get(get_project_graph))
        .route("/{project_id}/contexts", get(list_shared_contexts))
        .route(
            "/{project_id}/departments/{dept_id}/loop/pause",
            post(pause_department_loop),
        )
        .route(
            "/{project_id}/departments/{dept_id}/loop/resume",
            post(resume_department_loop),
        )
        .route(
            "/{project_id}/departments/{dept_id}/patrol",
            post(run_patrol),
        )
        .route("/{project_id}/loop-status", get(get_loop_statuses))
        .route(
            "/{project_id}/departments/{dept_id}/comms",
            get(list_department_comms),
        )
        .route("/{project_id}/execution/history", get(execution_history))
        .route("/{project_id}/webhooks/intake", post(webhook_intake))
        .route("/{project_id}/autonomy/metrics", get(get_autonomy_metrics))
        .route("/{project_id}/autonomy/audit", get(get_autonomy_audit))
        .route("/{project_id}/costs", get(get_costs))
        .route(
            "/{project_id}/costs/by-department",
            get(get_costs_by_department),
        )
        .route("/{project_id}/costs/by-model", get(get_costs_by_model))
        .route("/{project_id}/integrations/github", post(configure_github))
        .route(
            "/{project_id}/integrations/github/status",
            get(get_github_status),
        )
        // Plugin-style integrations
        .route(
            "/{project_id}/integrations/catalog",
            get(list_integration_catalog),
        )
        .route(
            "/{project_id}/integrations",
            get(list_integrations).post(install_integration),
        )
        .route(
            "/{project_id}/integrations/{integration_id}",
            get(get_integration)
                .patch(update_integration)
                .delete(uninstall_integration),
        )
        .route(
            "/{project_id}/integrations/{integration_id}/activate",
            post(activate_integration),
        )
        .route(
            "/{project_id}/integrations/{integration_id}/pause",
            post(pause_integration),
        )
        .route(
            "/{project_id}/benchmarks/results",
            get(list_benchmark_results),
        )
        .route(
            "/{project_id}/benchmarks/results/{run_id}",
            get(get_benchmark_result),
        )
        .route("/{project_id}/shadow/results", get(list_shadow_results))
        .route("/{project_id}/shadow/stats", get(get_shadow_stats))
        .route(
            "/{project_id}/shadow/recommendations",
            get(get_shadow_recommendations),
        )
        .route(
            "/{project_id}/shadow/recommendations/{rec_id}/apply",
            post(apply_shadow_recommendation),
        )
        .route(
            "/{project_id}/shadow/recommendations/{rec_id}/dismiss",
            post(dismiss_shadow_recommendation),
        )
        .route("/{project_id}/providers/health", get(get_provider_health))
        .route(
            "/{project_id}/providers/health/check",
            post(trigger_health_check),
        )
        .route(
            "/{project_id}/providers/{provider_name}/reset-circuit",
            post(reset_provider_circuit),
        )
        .route("/{project_id}/model-routing", get(get_model_routing))
        .route(
            "/{project_id}/model-routing/{category}",
            axum::routing::put(upsert_model_routing).delete(delete_model_routing),
        )
        .route(
            "/{project_id}/model-routing/{category}/promote-shadow",
            post(promote_shadow),
        )
        // A/B experiments
        .route(
            "/{project_id}/experiments",
            get(list_experiments).post(create_experiment),
        )
        .route(
            "/{project_id}/experiments/{experiment_id}",
            get(get_experiment_detail),
        )
        .route(
            "/{project_id}/experiments/{experiment_id}/start",
            post(start_experiment),
        )
        .route(
            "/{project_id}/experiments/{experiment_id}/stop",
            post(stop_experiment),
        )
        .route(
            "/{project_id}/experiments/{experiment_id}/auto-promote",
            post(toggle_auto_promote),
        )
        .route("/{project_id}/budget", get(get_budget).put(update_budget))
        .route(
            "/{project_id}/departments/{dept_id}/budget",
            get(get_department_budget),
        )
        .route(
            "/{project_id}/routing/analytics",
            get(get_routing_analytics),
        )
        .route(
            "/{project_id}/routing/analytics/timeseries",
            get(get_routing_timeseries),
        )
        .route(
            "/{project_id}/shadow/recommendations/{rec_id}/rollback",
            post(rollback_recommendation),
        )
        .route(
            "/{project_id}/shadow/recommendations/applied",
            get(get_applied_recommendations),
        )
        // Routing audit decisions
        .route(
            "/{project_id}/routing/decisions",
            get(get_routing_decisions),
        )
        // Cost estimation
        .route("/{project_id}/costs/estimate", get(get_cost_estimate))
        // Operations summary
        .route(
            "/{project_id}/operations/summary",
            get(get_operations_summary),
        )
        // Department model routing
        .route(
            "/{project_id}/departments/{dept_id}/model-routing",
            get(get_dept_model_routing),
        )
        .route(
            "/{project_id}/departments/{dept_id}/model-routing/{category}",
            axum::routing::put(upsert_dept_model_routing).delete(delete_dept_model_routing),
        )
        // Alerts
        .route("/{project_id}/alerts", get(list_alerts))
        .route(
            "/{project_id}/alerts/{alert_id}/acknowledge",
            post(acknowledge_alert),
        )
        .route("/{project_id}/alerts/detect", post(run_anomaly_detection))
        // Workflow templates
        .route(
            "/{project_id}/workflow-templates",
            get(list_workflow_templates).post(create_workflow_template),
        )
        .route(
            "/{project_id}/workflow-templates/{template_id}",
            get(get_workflow_template).delete(delete_workflow_template),
        )
        .route(
            "/{project_id}/workflow-templates/{template_id}/execute",
            post(execute_workflow_template),
        )
        // Health reports
        .route(
            "/{project_id}/health-reports",
            get(list_health_reports).post(generate_health_report),
        )
        // D-12: Workload, deadlocks, force timeout
        .route(
            "/{project_id}/departments/{dept_id}/workload",
            get(get_department_workload),
        )
        .route("/{project_id}/deadlocks", get(detect_deadlocks_handler))
        .route(
            "/{project_id}/departments/{dept_id}/tasks/{task_id}/timeout",
            post(force_timeout_task),
        )
}

fn learning_routes() -> Router<AppState> {
    Router::new()
        .route("/insights", get(list_insights))
        .route("/departments/{dept_id}/stats", get(learning_stats))
        .route("/departments/{dept_id}/episodes", get(list_episodes))
        .route(
            "/departments/{dept_id}/agents/{agent_id}/memory",
            get(agent_memory),
        )
        .route(
            "/departments/{dept_id}/agents/{agent_id}/profile",
            get(get_agent_profile),
        )
        .route(
            "/departments/{dept_id}/episodes/{episode_id}/feedback",
            axum::routing::patch(update_episode_feedback),
        )
        .route("/routing-feedback", get(get_routing_feedback))
        .route("/evolution/analysis", get(get_evolution_analysis))
}

fn department_routes() -> Router<AppState> {
    Router::new()
        .route("/", get(list_departments).post(create_department))
        .route(
            "/{dept_id}",
            get(get_department)
                .put(update_department)
                .delete(delete_department),
        )
        .nest("/{dept_id}/agents", agent_routes())
        .nest("/{dept_id}/tasks", task_routes())
}

fn agent_routes() -> Router<AppState> {
    Router::new()
        .route("/", get(list_agents).post(create_agent))
        .route(
            "/{agent_id}",
            get(get_agent).patch(update_agent).delete(delete_agent),
        )
}

fn task_routes() -> Router<AppState> {
    Router::new()
        .route("/", get(list_tasks).post(create_task))
        .route("/{task_id}", get(get_task))
        .route("/{task_id}/retry", post(retry_task))
        .route("/{task_id}/cancel", post(cancel_task))
        .route("/{task_id}/respond", post(respond_to_task))
        .route("/{task_id}/timeline", get(get_task_timeline))
}

fn proposal_routes() -> Router<AppState> {
    Router::new()
        .route("/", get(list_proposals))
        .route("/pending", get(list_pending_proposals))
        .route("/{proposal_id}", get(get_proposal))
        .route("/{proposal_id}/approve", post(approve_proposal))
        .route("/{proposal_id}/reject", post(reject_proposal))
}

fn suggestion_routes() -> Router<AppState> {
    Router::new()
        .route("/", get(list_suggestions))
        .route("/history", get(list_suggestion_history))
        .route("/stats", get(suggestion_stats))
        .route("/impacts", get(list_suggestion_impacts))
        .route("/{suggestion_id}/accept", post(accept_suggestion))
        .route("/{suggestion_id}/dismiss", post(dismiss_suggestion))
}

fn opportunity_routes() -> Router<AppState> {
    Router::new()
        .route("/", get(list_opportunities))
        .route("/scan", post(scan_opportunities))
        .route("/signals", get(list_opportunity_signals))
}

fn dashboard_routes() -> Router<AppState> {
    Router::new().route("/summary", get(dashboard_summary))
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn default_base_dir() -> PathBuf {
    std::env::var("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("/tmp"))
        .join(".agentCompany")
}

struct AppError(anyhow::Error);

impl IntoResponse for AppError {
    fn into_response(self) -> axum::response::Response {
        error!("v1 API error: {:#}", self.0);
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": self.0.to_string() })),
        )
            .into_response()
    }
}

impl<E: Into<anyhow::Error>> From<E> for AppError {
    fn from(err: E) -> Self {
        AppError(err.into())
    }
}

/// Check whether a CLI binary (claude, codex, gemini) is available on PATH.
async fn check_cli_available(cli_name: &str) -> bool {
    tokio::process::Command::new("which")
        .arg(cli_name)
        .output()
        .await
        .map(|output| output.status.success())
        .unwrap_or(false)
}

// ---------------------------------------------------------------------------
// Project handlers
// ---------------------------------------------------------------------------

async fn list_projects() -> Result<impl IntoResponse, AppError> {
    let base = default_base_dir();
    let project_store = ProjectStore::new(base.clone());
    let dept_store = DepartmentStore::new(base.clone());
    let agent_store = AgentStore::new(base.clone());
    let task_store = TaskStore::new(base.clone());
    let proposal_store = ProposalStore::new(base);

    let projects = project_store.list_projects().await?;
    let mut summaries = Vec::with_capacity(projects.len());

    for p in projects {
        let departments = dept_store.list_departments(&p.id).await.unwrap_or_default();
        let mut agent_count: u32 = 0;
        let mut active_tasks: u32 = 0;
        for dept in &departments {
            let agents = agent_store
                .list_agents(&p.id, &dept.id)
                .await
                .unwrap_or_default();
            agent_count += agents.len() as u32;
            let tasks = task_store
                .list_tasks(&p.id, &dept.id)
                .await
                .unwrap_or_default();
            active_tasks += tasks
                .iter()
                .filter(|t| t.status == TaskStatus::Running || t.status == TaskStatus::Queued)
                .count() as u32;
        }
        let pending_proposals = proposal_store
            .list_pending_proposals(&p.id)
            .await
            .unwrap_or_default()
            .len() as u32;

        summaries.push(ProjectSummary {
            id: p.id.clone(),
            name: p.name.clone(),
            department_count: departments.len() as u32,
            agent_count,
            active_tasks,
            pending_proposals,
            updated_at: p.updated_at,
        });
    }

    Ok(Json(ProjectListResponse {
        projects: summaries,
    }))
}

async fn create_project(
    State(state): State<AppState>,
    Json(req): Json<CreateProjectRequest>,
) -> Result<impl IntoResponse, AppError> {
    let project = state
        .project_service
        .create_project(req.name, req.description, req.settings)
        .await?;
    state
        .project_service
        .start_project_opportunity_scan_loop(project.id.clone())
        .await;
    Ok((
        StatusCode::CREATED,
        Json(ProjectResponse {
            project,
            stats: ProjectStats::default(),
        }),
    ))
}

async fn get_project(Path(project_id): Path<String>) -> Result<impl IntoResponse, AppError> {
    let base = default_base_dir();
    let project_store = ProjectStore::new(base.clone());
    let dept_store = DepartmentStore::new(base.clone());
    let agent_store = AgentStore::new(base.clone());
    let task_store = TaskStore::new(base.clone());
    let proposal_store = ProposalStore::new(base);

    let project = match project_store.get_project(&project_id).await? {
        Some(p) => p,
        None => {
            return Ok((
                StatusCode::NOT_FOUND,
                Json(json!({ "error": format!("project not found: {project_id}") })),
            )
                .into_response());
        }
    };

    let departments = dept_store
        .list_departments(&project_id)
        .await
        .unwrap_or_default();
    let mut agent_count: u32 = 0;
    let mut active_tasks: u32 = 0;
    for dept in &departments {
        let agents = agent_store
            .list_agents(&project_id, &dept.id)
            .await
            .unwrap_or_default();
        agent_count += agents.len() as u32;
        let tasks = task_store
            .list_tasks(&project_id, &dept.id)
            .await
            .unwrap_or_default();
        active_tasks += tasks
            .iter()
            .filter(|t| t.status == TaskStatus::Running || t.status == TaskStatus::Queued)
            .count() as u32;
    }
    let pending_proposals = proposal_store
        .list_pending_proposals(&project_id)
        .await
        .unwrap_or_default()
        .len() as u32;

    Ok((
        StatusCode::OK,
        Json(ProjectResponse {
            project,
            stats: ProjectStats {
                department_count: departments.len() as u32,
                agent_count,
                active_tasks,
                pending_proposals,
            },
        }),
    )
        .into_response())
}

async fn update_project(
    Path(project_id): Path<String>,
    Json(req): Json<UpdateProjectRequest>,
) -> Result<impl IntoResponse, AppError> {
    let store = ProjectStore::new(default_base_dir());
    let mut project = match store.get_project(&project_id).await? {
        Some(p) => p,
        None => {
            return Ok((
                StatusCode::NOT_FOUND,
                Json(json!({ "error": format!("project not found: {project_id}") })),
            )
                .into_response());
        }
    };

    if let Some(name) = req.name {
        project.name = name;
    }
    if let Some(desc) = req.description {
        project.description = Some(desc);
    }
    if let Some(settings) = req.settings {
        project.settings = settings;
    }
    project.updated_at = Utc::now();

    store.save_project(&project).await?;
    Ok((
        StatusCode::OK,
        Json(ProjectResponse {
            project,
            stats: ProjectStats::default(),
        }),
    )
        .into_response())
}

async fn delete_project(Path(project_id): Path<String>) -> Result<impl IntoResponse, AppError> {
    let store = ProjectStore::new(default_base_dir());
    let exists = store.get_project(&project_id).await?.is_some();
    if !exists {
        return Ok((
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("project not found: {project_id}") })),
        )
            .into_response());
    }
    store.delete_project(&project_id).await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

// ---------------------------------------------------------------------------
// Department handlers
// ---------------------------------------------------------------------------

async fn list_departments(Path(project_id): Path<String>) -> Result<impl IntoResponse, AppError> {
    let base = default_base_dir();
    let dept_store = DepartmentStore::new(base.clone());
    let agent_store = AgentStore::new(base.clone());
    let task_store = TaskStore::new(base);

    let departments = dept_store.list_departments(&project_id).await?;
    let mut responses = Vec::with_capacity(departments.len());

    for dept in departments {
        let agents = agent_store
            .list_agents(&project_id, &dept.id)
            .await
            .unwrap_or_default();
        let tasks = task_store
            .list_tasks(&project_id, &dept.id)
            .await
            .unwrap_or_default();
        let active_tasks = tasks
            .iter()
            .filter(|t| t.status == TaskStatus::Running || t.status == TaskStatus::Queued)
            .count() as u32;

        responses.push(DepartmentResponse {
            department: dept,
            agent_count: agents.len() as u32,
            active_tasks,
        });
    }

    Ok(Json(DepartmentListResponse {
        departments: responses,
    }))
}

async fn create_department(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
    Json(req): Json<CreateDepartmentRequest>,
) -> Result<impl IntoResponse, AppError> {
    let workdir_path = PathBuf::from(&req.workdir);
    if tokio::fs::metadata(&workdir_path).await.is_err() {
        return Ok((
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": format!("workdir does not exist: {}", req.workdir) })),
        )
            .into_response());
    }

    let category: DepartmentCategory =
        req.category
            .parse()
            .unwrap_or_else(|_: std::convert::Infallible| {
                // DepartmentCategory::FromStr is infallible, this branch is unreachable
                unreachable!()
            });

    let department = state
        .project_service
        .create_department(
            &project_id,
            req.name,
            category,
            workdir_path,
            req.description,
            req.settings,
        )
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(DepartmentResponse {
            department,
            agent_count: 0,
            active_tasks: 0,
        }),
    )
        .into_response())
}

async fn get_department(
    Path((project_id, dept_id)): Path<(String, String)>,
) -> Result<impl IntoResponse, AppError> {
    let base = default_base_dir();
    let dept_store = DepartmentStore::new(base.clone());
    let agent_store = AgentStore::new(base.clone());
    let task_store = TaskStore::new(base);

    let department = match dept_store.get_department(&project_id, &dept_id).await? {
        Some(d) => d,
        None => {
            return Ok((
                StatusCode::NOT_FOUND,
                Json(json!({ "error": format!("department not found: {dept_id}") })),
            )
                .into_response());
        }
    };

    let agents = agent_store
        .list_agents(&project_id, &dept_id)
        .await
        .unwrap_or_default();
    let tasks = task_store
        .list_tasks(&project_id, &dept_id)
        .await
        .unwrap_or_default();
    let active_tasks = tasks
        .iter()
        .filter(|t| t.status == TaskStatus::Running || t.status == TaskStatus::Queued)
        .count() as u32;

    Ok((
        StatusCode::OK,
        Json(DepartmentResponse {
            department,
            agent_count: agents.len() as u32,
            active_tasks,
        }),
    )
        .into_response())
}

async fn update_department(
    Path((project_id, dept_id)): Path<(String, String)>,
    Json(req): Json<UpdateDepartmentRequest>,
) -> Result<impl IntoResponse, AppError> {
    let dept_store = DepartmentStore::new(default_base_dir());
    let mut department = match dept_store.get_department(&project_id, &dept_id).await? {
        Some(d) => d,
        None => {
            return Ok((
                StatusCode::NOT_FOUND,
                Json(json!({ "error": format!("department not found: {dept_id}") })),
            )
                .into_response());
        }
    };

    if let Some(name) = req.name {
        department.name = name;
    }
    if let Some(desc) = req.description {
        department.description = Some(desc);
    }
    if let Some(settings) = req.settings {
        department.settings = settings;
    }
    department.updated_at = Utc::now();

    dept_store.save_department(&department).await?;
    Ok((
        StatusCode::OK,
        Json(DepartmentResponse {
            department,
            agent_count: 0,
            active_tasks: 0,
        }),
    )
        .into_response())
}

async fn delete_department(
    Path((project_id, dept_id)): Path<(String, String)>,
) -> Result<impl IntoResponse, AppError> {
    let dept_store = DepartmentStore::new(default_base_dir());
    let exists = dept_store
        .get_department(&project_id, &dept_id)
        .await?
        .is_some();
    if !exists {
        return Ok((
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("department not found: {dept_id}") })),
        )
            .into_response());
    }
    dept_store.delete_department(&project_id, &dept_id).await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

// ---------------------------------------------------------------------------
// Agent handlers
// ---------------------------------------------------------------------------

async fn list_agents(
    Path((project_id, dept_id)): Path<(String, String)>,
) -> Result<impl IntoResponse, AppError> {
    let agent_store = AgentStore::new(default_base_dir());
    let agents = agent_store.list_agents(&project_id, &dept_id).await?;

    let mut responses = Vec::with_capacity(agents.len());
    for agent in agents {
        let cli_name = agent.agent_type.to_string();
        let cli_available = check_cli_available(&cli_name).await;
        responses.push(AgentResponse {
            agent,
            cli_available,
        });
    }

    Ok(Json(AgentListResponse { agents: responses }))
}

async fn create_agent(
    State(state): State<AppState>,
    Path((project_id, dept_id)): Path<(String, String)>,
    Json(req): Json<CreateAgentRequest>,
) -> Result<impl IntoResponse, AppError> {
    let agent_type: AgentType = req
        .agent_type
        .parse()
        .map_err(|e: String| anyhow::anyhow!(e))?;

    let cli_name = agent_type.to_string();
    let cli_available = check_cli_available(&cli_name).await;

    let role = AgentRole {
        name: req.role.name,
        description: req.role.description,
        capabilities: req.role.capabilities,
    };

    let agent = state
        .project_service
        .create_agent(
            &project_id,
            &dept_id,
            req.name,
            agent_type,
            role,
            req.model_override,
            req.settings,
        )
        .await?;
    Ok((
        StatusCode::CREATED,
        Json(AgentResponse {
            agent,
            cli_available,
        }),
    ))
}

async fn get_agent(
    Path((project_id, dept_id, agent_id)): Path<(String, String, String)>,
) -> Result<impl IntoResponse, AppError> {
    let agent_store = AgentStore::new(default_base_dir());
    let agent = match agent_store
        .get_agent(&project_id, &dept_id, &agent_id)
        .await?
    {
        Some(a) => a,
        None => {
            return Ok((
                StatusCode::NOT_FOUND,
                Json(json!({ "error": format!("agent not found: {agent_id}") })),
            )
                .into_response());
        }
    };

    let cli_name = agent.agent_type.to_string();
    let cli_available = check_cli_available(&cli_name).await;
    Ok((
        StatusCode::OK,
        Json(AgentResponse {
            agent,
            cli_available,
        }),
    )
        .into_response())
}

async fn update_agent(
    Path((project_id, dept_id, agent_id)): Path<(String, String, String)>,
    Json(req): Json<UpdateAgentRequest>,
) -> Result<impl IntoResponse, AppError> {
    let agent_store = AgentStore::new(default_base_dir());
    let mut agent = match agent_store
        .get_agent(&project_id, &dept_id, &agent_id)
        .await?
    {
        Some(a) => a,
        None => {
            return Ok((
                StatusCode::NOT_FOUND,
                Json(json!({ "error": format!("agent not found: {agent_id}") })),
            )
                .into_response());
        }
    };

    if let Some(name) = req.name {
        agent.name = name;
    }
    if let Some(agent_type) = req.agent_type {
        agent.agent_type = agent_type.parse().map_err(|e: String| anyhow::anyhow!(e))?;
    }
    if let Some(role_dto) = req.role {
        agent.role = AgentRole {
            name: role_dto.name,
            description: role_dto.description,
            capabilities: role_dto.capabilities,
        };
    }
    if let Some(model) = req.model_override {
        agent.model_override = if model.trim().is_empty() {
            None
        } else {
            Some(model)
        };
    }
    if let Some(active) = req.is_active {
        agent.is_active = active;
    }
    if let Some(settings) = req.settings {
        agent.settings = settings;
    }

    agent_store.save_agent(&agent).await?;
    let cli_name = agent.agent_type.to_string();
    let cli_available = check_cli_available(&cli_name).await;
    Ok((
        StatusCode::OK,
        Json(AgentResponse {
            agent,
            cli_available,
        }),
    )
        .into_response())
}

async fn delete_agent(
    Path((project_id, dept_id, agent_id)): Path<(String, String, String)>,
) -> Result<impl IntoResponse, AppError> {
    let agent_store = AgentStore::new(default_base_dir());
    let exists = agent_store
        .get_agent(&project_id, &dept_id, &agent_id)
        .await?
        .is_some();
    if !exists {
        return Ok((
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("agent not found: {agent_id}") })),
        )
            .into_response());
    }
    agent_store
        .delete_agent(&project_id, &dept_id, &agent_id)
        .await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

// ---------------------------------------------------------------------------
// Task handlers
// ---------------------------------------------------------------------------

async fn list_tasks(
    Path((project_id, dept_id)): Path<(String, String)>,
) -> Result<impl IntoResponse, AppError> {
    let task_store = TaskStore::new(default_base_dir());
    let tasks = task_store.list_tasks(&project_id, &dept_id).await?;
    Ok(Json(TaskListResponse { tasks }))
}

async fn create_task(
    State(state): State<AppState>,
    Path((project_id, dept_id)): Path<(String, String)>,
    Json(req): Json<CreateTaskRequest>,
) -> Result<impl IntoResponse, AppError> {
    let priority = req.priority.unwrap_or_default();
    let max_retries = req.max_retries.unwrap_or(0).min(5);
    let tags = req.tags.unwrap_or_default();
    let category = req.category;
    let depends_on = req.depends_on.unwrap_or_default();
    let task = state
        .project_service
        .submit_task_with_priority(
            &project_id,
            &dept_id,
            req.title,
            req.description,
            &req.assigned_agent_id,
            None,
            priority,
            max_retries,
            tags,
            category,
            depends_on,
        )
        .await?;
    Ok((StatusCode::CREATED, Json(task)))
}

async fn get_task(
    Path((project_id, dept_id, task_id)): Path<(String, String, String)>,
) -> Result<impl IntoResponse, AppError> {
    let task_store = TaskStore::new(default_base_dir());
    match task_store.get_task(&project_id, &dept_id, &task_id).await? {
        Some(task) => Ok((StatusCode::OK, Json(json!(task))).into_response()),
        None => Ok((
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("task not found: {task_id}") })),
        )
            .into_response()),
    }
}

async fn retry_task(
    State(state): State<AppState>,
    Path((project_id, dept_id, task_id)): Path<(String, String, String)>,
) -> Result<impl IntoResponse, AppError> {
    let new_task = state
        .project_service
        .retry_task(&project_id, &dept_id, &task_id)
        .await?;

    // Start execution loop if not already running
    if !state.project_service.is_project_running(&project_id).await {
        state
            .project_service
            .start_all_department_loops(&project_id, std::time::Duration::from_secs(5))
            .await;
    }

    Ok((StatusCode::CREATED, Json(new_task)))
}

async fn cancel_task(
    State(state): State<AppState>,
    Path((project_id, dept_id, task_id)): Path<(String, String, String)>,
) -> Result<impl IntoResponse, AppError> {
    state
        .project_service
        .cancel_task(&project_id, &dept_id, &task_id)
        .await?;

    Ok(Json(json!({
        "status": "cancelled",
        "taskId": task_id,
    })))
}

async fn respond_to_task(
    State(state): State<AppState>,
    Path((project_id, dept_id, task_id)): Path<(String, String, String)>,
    Json(req): Json<TaskRespondRequest>,
) -> Result<impl IntoResponse, AppError> {
    let task = state
        .project_service
        .respond_to_task(&project_id, &dept_id, &task_id, &req.response)
        .await?;

    // If no execution loop is running, start one so the task gets picked up
    if !state.project_service.is_project_running(&project_id).await {
        let svc = state.project_service.clone();
        let pid = project_id.clone();
        tokio::spawn(async move {
            svc.start_all_department_loops(&pid, std::time::Duration::from_secs(5))
                .await;
        });
    }

    Ok(Json(json!({
        "status": "resumed",
        "task": task,
    })))
}

// ---------------------------------------------------------------------------
// Project-level task handlers
// ---------------------------------------------------------------------------

/// GET /api/v1/projects/{project_id}/tasks?status=...&department_id=...&priority=...
async fn list_project_tasks(
    Path(project_id): Path<String>,
    Query(query): Query<ProjectTasksQuery>,
) -> Result<impl IntoResponse, AppError> {
    let base = default_base_dir();
    let task_store = TaskStore::new(base.clone());
    let dept_store = DepartmentStore::new(base.clone());
    let agent_store = AgentStore::new(base.clone());

    // 1. Get all tasks across departments
    let all_tasks = task_store.list_all_project_tasks(&project_id).await?;

    // 2. Build department name lookup
    let departments = dept_store.list_departments(&project_id).await?;
    let dept_map: std::collections::HashMap<String, String> = departments
        .iter()
        .map(|d| (d.id.clone(), d.name.clone()))
        .collect();

    // 3. Build agent name lookup (across all departments)
    let mut agent_map: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    for dept in &departments {
        let agents = agent_store.list_agents(&project_id, &dept.id).await?;
        for agent in agents {
            agent_map.insert(agent.id.clone(), agent.name.clone());
        }
    }

    // 4. Filter and enrich
    let enriched: Vec<EnrichedTaskDto> = all_tasks
        .into_iter()
        .filter(|t| {
            if let Some(ref s) = query.status {
                let task_status = format!("{:?}", t.status).to_lowercase();
                if task_status != s.to_lowercase() {
                    return false;
                }
            }
            if let Some(ref d) = query.department_id {
                if t.department_id != *d {
                    return false;
                }
            }
            if let Some(ref p) = query.priority {
                let task_priority = format!("{:?}", t.priority).to_lowercase();
                if task_priority != p.to_lowercase() {
                    return false;
                }
            }
            true
        })
        .map(|t| {
            let dept_name = dept_map
                .get(&t.department_id)
                .cloned()
                .unwrap_or_else(|| t.department_id.clone());
            let agent_name = agent_map
                .get(&t.assigned_agent_id)
                .cloned()
                .unwrap_or_else(|| t.assigned_agent_id.clone());
            EnrichedTaskDto {
                task: t,
                department_name: dept_name,
                agent_name,
            }
        })
        .collect();

    Ok(Json(ProjectTaskListResponse { tasks: enriched }))
}

// ---------------------------------------------------------------------------
// Proposal handlers
// ---------------------------------------------------------------------------

async fn list_proposals(Path(project_id): Path<String>) -> Result<impl IntoResponse, AppError> {
    let proposal_store = ProposalStore::new(default_base_dir());
    let proposals = proposal_store.list_proposals(&project_id).await?;
    Ok(Json(ProposalListResponse { proposals }))
}

async fn list_pending_proposals(
    Path(project_id): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    let proposal_store = ProposalStore::new(default_base_dir());
    let proposals = proposal_store.list_pending_proposals(&project_id).await?;
    Ok(Json(ProposalListResponse { proposals }))
}

async fn get_proposal(
    Path((project_id, proposal_id)): Path<(String, String)>,
) -> Result<impl IntoResponse, AppError> {
    let proposal_store = ProposalStore::new(default_base_dir());
    match proposal_store
        .get_proposal(&project_id, &proposal_id)
        .await?
    {
        Some(proposal) => Ok((StatusCode::OK, Json(json!(proposal))).into_response()),
        None => Ok((
            StatusCode::NOT_FOUND,
            Json(json!({ "error": format!("proposal not found: {proposal_id}") })),
        )
            .into_response()),
    }
}

async fn list_opportunities(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    let opportunities = state
        .project_service
        .list_opportunities(&project_id)
        .await?;
    Ok(Json(OpportunityListResponse { opportunities }))
}

async fn scan_opportunities(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    let report = state
        .project_service
        .scan_opportunities(&project_id, None)
        .await?;
    Ok(Json(OpportunityScanResponse::from(report)))
}

async fn list_opportunity_signals(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    let signals = state
        .project_service
        .list_opportunity_signals(&project_id, None)
        .await?;
    Ok(Json(OpportunitySignalListResponse { signals }))
}

async fn approve_proposal(
    State(state): State<AppState>,
    Path((project_id, proposal_id)): Path<(String, String)>,
    body: Option<Json<ApproveProposalRequest>>,
) -> Result<impl IntoResponse, AppError> {
    let comment = body.and_then(|Json(req)| req.comment);
    let tasks = state
        .project_service
        .approve_proposal(&project_id, &proposal_id, comment)
        .await;

    match tasks {
        Ok(_created_tasks) => Ok((
            StatusCode::OK,
            Json(ApproveProposalResponse {
                proposal_id,
                status: "approved".to_string(),
            }),
        )
            .into_response()),
        Err(e) => {
            let msg = e.to_string();
            if msg.contains("not found") {
                Ok((StatusCode::NOT_FOUND, Json(json!({ "error": msg }))).into_response())
            } else {
                Err(AppError(e))
            }
        }
    }
}

async fn reject_proposal(
    State(state): State<AppState>,
    Path((project_id, proposal_id)): Path<(String, String)>,
    body: Option<Json<ApproveProposalRequest>>,
) -> Result<impl IntoResponse, AppError> {
    // Apply user comment if provided before rejecting
    if let Some(Json(req)) = &body {
        if let Some(ref comment) = req.comment {
            // Save comment on the proposal before rejecting
            let proposal_store = ProposalStore::new(default_base_dir());
            if let Ok(Some(mut proposal)) =
                proposal_store.get_proposal(&project_id, &proposal_id).await
            {
                proposal.user_comment = Some(comment.clone());
                let _ = proposal_store.save_proposal(&proposal).await;
            }
        }
    }

    match state
        .project_service
        .reject_proposal(&project_id, &proposal_id)
        .await
    {
        Ok(()) => Ok((
            StatusCode::OK,
            Json(ApproveProposalResponse {
                proposal_id,
                status: "rejected".to_string(),
            }),
        )
            .into_response()),
        Err(e) => {
            let msg = e.to_string();
            if msg.contains("not found") {
                Ok((StatusCode::NOT_FOUND, Json(json!({ "error": msg }))).into_response())
            } else {
                Err(AppError(e))
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Suggestion handlers
// ---------------------------------------------------------------------------

async fn list_suggestions(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    let suggestions = state
        .project_service
        .list_pending_suggestions(&project_id)
        .await?;
    Ok(Json(json!({ "suggestions": suggestions })))
}

async fn accept_suggestion(
    State(state): State<AppState>,
    Path((project_id, suggestion_id)): Path<(String, String)>,
) -> Result<impl IntoResponse, AppError> {
    match state
        .project_service
        .accept_suggestion(&project_id, &suggestion_id)
        .await
    {
        Ok(s) => Ok((
            StatusCode::OK,
            Json(json!({
                "suggestion_id": s.id,
                "status": "accepted",
                "execution_result": s.execution_result,
                "executed_at": s.executed_at,
            })),
        )
            .into_response()),
        Err(e) => {
            let msg = e.to_string();
            if msg.contains("not found") {
                Ok((StatusCode::NOT_FOUND, Json(json!({ "error": msg }))).into_response())
            } else {
                Err(AppError(e))
            }
        }
    }
}

async fn list_suggestion_history(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    let suggestions = state
        .project_service
        .list_suggestion_history(&project_id)
        .await?;
    Ok(Json(json!({ "suggestions": suggestions })))
}

#[derive(Deserialize)]
struct DismissBody {
    #[serde(default)]
    reason: Option<String>,
}

async fn dismiss_suggestion(
    State(state): State<AppState>,
    Path((project_id, suggestion_id)): Path<(String, String)>,
    body: Option<Json<DismissBody>>,
) -> Result<impl IntoResponse, AppError> {
    let reason = body.and_then(|b| b.0.reason);
    match state
        .project_service
        .dismiss_suggestion(&project_id, &suggestion_id, reason)
        .await
    {
        Ok(s) => Ok((
            StatusCode::OK,
            Json(json!({ "suggestion_id": s.id, "status": "dismissed" })),
        )
            .into_response()),
        Err(e) => {
            let msg = e.to_string();
            if msg.contains("not found") {
                Ok((StatusCode::NOT_FOUND, Json(json!({ "error": msg }))).into_response())
            } else {
                Err(AppError(e))
            }
        }
    }
}

async fn list_suggestion_impacts(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    let impacts = state
        .project_service
        .list_suggestion_impacts(&project_id)
        .await;
    Ok(Json(json!({ "impacts": impacts })))
}

async fn suggestion_stats(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    let stats = state.project_service.suggestion_stats(&project_id).await?;
    Ok(Json(serde_json::to_value(stats).unwrap_or_default()))
}

// ---------------------------------------------------------------------------
// Dashboard handler
// ---------------------------------------------------------------------------

async fn dashboard_summary(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    // Use ProjectService for the core data aggregation
    let dashboard = match state
        .project_service
        .get_dashboard_summary(&project_id)
        .await
    {
        Ok(d) => d,
        Err(e) => {
            let msg = e.to_string();
            if msg.contains("not found") {
                return Ok((StatusCode::NOT_FOUND, Json(json!({ "error": msg }))).into_response());
            }
            return Err(AppError(e));
        }
    };

    // The dashboard endpoint has a richer response with agent-level details,
    // so we augment the ProjectService data with per-agent task information.
    let base = default_base_dir();
    let task_store = TaskStore::new(base);
    let today = Utc::now().date_naive();
    let mut total_completed_today: u32 = 0;
    let mut dept_overviews = Vec::with_capacity(dashboard.departments.len());

    for dept_data in &dashboard.departments {
        let tasks = task_store
            .list_tasks(&project_id, &dept_data.department.id)
            .await
            .unwrap_or_default();

        let completed_today_in_dept = tasks
            .iter()
            .filter(|t| {
                t.status == TaskStatus::Completed
                    && t.completed_at
                        .map(|c| c.date_naive() == today)
                        .unwrap_or(false)
            })
            .count() as u32;
        total_completed_today += completed_today_in_dept;

        let mut agent_overviews = Vec::with_capacity(dept_data.agents.len());
        for agent in &dept_data.agents {
            let agent_tasks: Vec<&Task> = tasks
                .iter()
                .filter(|t| t.assigned_agent_id == agent.id)
                .collect();
            let current_task = agent_tasks
                .iter()
                .find(|t| t.status == TaskStatus::Running)
                .map(|t| t.title.clone());
            let tasks_completed_today = agent_tasks
                .iter()
                .filter(|t| {
                    t.status == TaskStatus::Completed
                        && t.completed_at
                            .map(|c| c.date_naive() == today)
                            .unwrap_or(false)
                })
                .count() as u32;
            let status = if !agent.is_active {
                "inactive"
            } else if current_task.is_some() {
                "working"
            } else {
                "idle"
            };

            agent_overviews.push(AgentOverviewDto {
                id: agent.id.clone(),
                name: agent.name.clone(),
                agent_type: agent.agent_type.to_string(),
                status: status.to_string(),
                current_task,
                tasks_completed_today,
            });
        }

        dept_overviews.push(DepartmentOverviewDto {
            id: dept_data.department.id.clone(),
            name: dept_data.department.name.clone(),
            category: dept_data.department.category.to_string(),
            agents: agent_overviews,
        });
    }

    Ok((
        StatusCode::OK,
        Json(DashboardSummaryResponse {
            project: DashboardProjectInfo {
                id: dashboard.project_id,
                name: dashboard.project_name,
                settings: dashboard.settings,
            },
            departments: dept_overviews,
            pending_proposals: dashboard.pending_proposals,
            active_tasks: dashboard.active_tasks,
            completed_tasks_today: total_completed_today,
            total_tasks: dashboard.total_tasks,
            failed_tasks: dashboard.failed_tasks,
            total_agents: dashboard.total_agents,
            working_agents: dashboard.working_agents,
            success_rate: dashboard.success_rate,
            department_analytics: dashboard.department_analytics,
            opportunity_scan_status: dashboard.opportunity_scan_status,
        }),
    )
        .into_response())
}

// ---------------------------------------------------------------------------
// Migration handlers
// ---------------------------------------------------------------------------

async fn migration_status(State(state): State<AppState>) -> Result<impl IntoResponse, AppError> {
    let status = state.project_service.migration_status().await;
    Ok(Json(status))
}

async fn run_migration(State(state): State<AppState>) -> Result<impl IntoResponse, AppError> {
    match state.project_service.run_migration().await {
        Ok(Some(result)) => Ok((
            StatusCode::OK,
            Json(json!({
                "status": "migrated",
                "result": result,
            })),
        )
            .into_response()),
        Ok(None) => Ok((
            StatusCode::OK,
            Json(json!({
                "status": "already_migrated",
            })),
        )
            .into_response()),
        Err(e) => Err(AppError(e)),
    }
}

// ---------------------------------------------------------------------------
// Execution loop handlers
// ---------------------------------------------------------------------------

async fn start_execution(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    let interval = std::time::Duration::from_secs(5);
    state
        .project_service
        .start_all_department_loops(&project_id, interval)
        .await;

    Ok((
        StatusCode::OK,
        Json(json!({
            "status": "started",
            "projectId": project_id,
        })),
    ))
}

async fn execution_status(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    let running = state.project_service.is_project_running(&project_id).await;
    Ok(Json(json!({
        "running": running,
        "projectId": project_id,
    })))
}

// ---------------------------------------------------------------------------
// Loop control
// ---------------------------------------------------------------------------

async fn pause_department_loop(
    State(state): State<AppState>,
    Path((project_id, dept_id)): Path<(String, String)>,
) -> impl IntoResponse {
    state
        .project_service
        .pause_department_loop(&project_id, &dept_id)
        .await;
    (StatusCode::OK, Json(json!({ "status": "paused" })))
}

async fn resume_department_loop(
    State(state): State<AppState>,
    Path((project_id, dept_id)): Path<(String, String)>,
) -> impl IntoResponse {
    state
        .project_service
        .resume_department_loop(&project_id, &dept_id)
        .await;
    (StatusCode::OK, Json(json!({ "status": "resumed" })))
}

async fn get_loop_statuses(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
) -> impl IntoResponse {
    let statuses = state.project_service.get_loop_statuses(&project_id).await;
    (StatusCode::OK, Json(json!({ "statuses": statuses })))
}

// ---------------------------------------------------------------------------
// Chat handler
// ---------------------------------------------------------------------------

async fn project_chat(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
    Json(req): Json<ChatRequest>,
) -> Result<impl IntoResponse, AppError> {
    let message = req.message.trim().to_string();
    if message.is_empty() {
        return Ok((
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "message is required" })),
        )
            .into_response());
    }

    let results = state
        .project_service
        .route_chat_message_and_start_execution(
            &project_id,
            &message,
            req.target_dept_ids.as_deref(),
            req.target_agent_ids.as_deref(),
            std::time::Duration::from_secs(5),
            req.orchestrator_type.as_deref(),
            req.orchestrator_model.as_deref(),
        )
        .await;

    match results {
        Ok((tasks, orchestrator_reasoning)) => {
            let assignments: Vec<TaskAssignment> = tasks
                .iter()
                .map(|(task, dept_name, agent_name)| TaskAssignment {
                    task_id: task.id.clone(),
                    department_id: task.department_id.clone(),
                    department_name: dept_name.clone(),
                    agent_id: task.assigned_agent_id.clone(),
                    agent_name: agent_name.clone(),
                    title: task.title.clone(),
                })
                .collect();

            let dept_names: Vec<&str> = assignments
                .iter()
                .map(|a| a.department_name.as_str())
                .collect();
            let summary = if assignments.is_empty() {
                "No tasks could be created. Make sure departments have active agents.".to_string()
            } else if assignments.len() == 1 {
                format!("Task assigned to {} department.", dept_names[0])
            } else {
                format!(
                    "Tasks distributed to {} departments: {}.",
                    assignments.len(),
                    dept_names.join(", ")
                )
            };

            // Broadcast chat event via WebSocket
            let ws_msg = serde_json::json!({
                "type": "chat:response",
                "projectId": project_id,
                "message": message,
                "summary": summary,
                "tasksCreated": assignments.len(),
            });
            let _ = state.project_service.ws_sender().send(ws_msg.to_string());

            Ok((
                StatusCode::OK,
                Json(ChatResponse {
                    tasks_created: assignments,
                    summary,
                    orchestrator_reasoning,
                }),
            )
                .into_response())
        }
        Err(e) => {
            let msg = e.to_string();
            if msg.contains("no departments") {
                Ok((StatusCode::BAD_REQUEST, Json(json!({ "error": msg }))).into_response())
            } else {
                Err(AppError(e))
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Orchestrator handlers
// ---------------------------------------------------------------------------

async fn get_orchestrator_config(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    let config = state
        .project_service
        .get_orchestrator_config(&project_id)
        .await?;

    Ok(Json(json!({
        "enabled": config.enabled,
        "agent_type": config.agent_type,
        "model_override": config.model_override,
    })))
}

async fn update_orchestrator(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
    Json(req): Json<crate::application::dto::project::UpdateOrchestratorRequest>,
) -> Result<impl IntoResponse, AppError> {
    let config = state
        .project_service
        .update_orchestrator_config(
            &project_id,
            req.enabled,
            req.agent_type.as_deref(),
            req.model_override.as_deref(),
        )
        .await?;

    Ok(Json(json!({
        "enabled": config.enabled,
        "agent_type": config.agent_type,
        "model_override": config.model_override,
    })))
}

// ---------------------------------------------------------------------------
// Learning handlers
// ---------------------------------------------------------------------------

async fn list_insights(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    let insights = state
        .project_service
        .learning()
        .list_insights(&project_id)
        .await?;
    Ok(Json(json!({ "insights": insights })))
}

async fn learning_stats(
    State(state): State<AppState>,
    Path((project_id, dept_id)): Path<(String, String)>,
) -> Result<impl IntoResponse, AppError> {
    let stats = state
        .project_service
        .learning()
        .get_learning_stats(&project_id, &dept_id)
        .await?;
    Ok(Json(stats))
}

async fn list_episodes(
    State(state): State<AppState>,
    Path((project_id, dept_id)): Path<(String, String)>,
) -> Result<impl IntoResponse, AppError> {
    let episodes = state
        .project_service
        .learning()
        .list_episodes(&project_id, &dept_id)
        .await?;
    Ok(Json(json!({ "episodes": episodes })))
}

async fn agent_memory(
    State(state): State<AppState>,
    Path((project_id, dept_id, agent_id)): Path<(String, String, String)>,
) -> Result<impl IntoResponse, AppError> {
    let memory = state
        .project_service
        .learning()
        .get_agent_memory(&project_id, &dept_id, &agent_id)
        .await?;
    match memory {
        Some(m) => Ok((StatusCode::OK, Json(json!(m))).into_response()),
        None => Ok((
            StatusCode::NOT_FOUND,
            Json(json!({
                "error": format!("no memory found for agent {agent_id}")
            })),
        )
            .into_response()),
    }
}

#[derive(Debug, Deserialize)]
struct EpisodeFeedbackRequest {
    patch_accepted: bool,
    #[serde(default)]
    reason: Option<String>,
}

async fn update_episode_feedback(
    State(state): State<AppState>,
    Path((project_id, dept_id, episode_id)): Path<(String, String, String)>,
    Json(body): Json<EpisodeFeedbackRequest>,
) -> Result<impl IntoResponse, AppError> {
    let episode = state
        .project_service
        .learning()
        .update_episode_feedback(
            &project_id,
            &dept_id,
            &episode_id,
            body.patch_accepted,
            body.reason,
        )
        .await?;
    Ok(Json(json!({ "episode": episode })))
}

// ---------------------------------------------------------------------------
// Graph handler
// ---------------------------------------------------------------------------

async fn get_project_graph(Path(project_id): Path<String>) -> Result<impl IntoResponse, AppError> {
    let base = default_base_dir();
    let graph =
        crate::infrastructure::graph_analysis::build_project_graph(&project_id, &base).await?;
    Ok(Json(graph))
}

// ---------------------------------------------------------------------------
// Comms handler
// ---------------------------------------------------------------------------

async fn list_department_comms(
    State(state): State<AppState>,
    Path((project_id, dept_id)): Path<(String, String)>,
) -> Result<impl IntoResponse, AppError> {
    let messages = state
        .project_service
        .list_department_comms(&project_id, &dept_id)
        .await?;

    Ok(Json(CommsListResponse { messages }))
}

// ---------------------------------------------------------------------------
// Execution history handler
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct ExecutionHistoryQuery {
    #[serde(default = "default_history_limit")]
    limit: usize,
}

fn default_history_limit() -> usize {
    20
}

async fn execution_history(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
    Query(query): Query<ExecutionHistoryQuery>,
) -> Result<impl IntoResponse, AppError> {
    let limit = query.limit.min(100);
    let history = state
        .project_service
        .list_execution_history(&project_id, limit)
        .await?;

    Ok(Json(ProjectTaskListResponse { tasks: history }))
}

// ---------------------------------------------------------------------------
// Patrol + SharedContext handlers
// ---------------------------------------------------------------------------

async fn run_patrol(
    State(state): State<AppState>,
    Path((project_id, dept_id)): Path<(String, String)>,
) -> Result<impl IntoResponse, AppError> {
    let result = state
        .project_service
        .run_patrol(&project_id, &dept_id)
        .await?;
    Ok(Json(result))
}

async fn list_shared_contexts(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
) -> Result<impl IntoResponse, AppError> {
    let contexts = state
        .project_service
        .list_shared_contexts(&project_id)
        .await?;
    Ok(Json(json!({ "contexts": contexts })))
}

// ---------------------------------------------------------------------------
// Browse directories handler
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct BrowseQuery {
    path: Option<String>,
}

async fn browse_directories(Query(query): Query<BrowseQuery>) -> impl IntoResponse {
    let input = query.path.unwrap_or_default();

    // Expand ~ to home directory
    let expanded = if input.starts_with('~') {
        if let Ok(home) = std::env::var("HOME") {
            format!("{}{}", home, &input[1..])
        } else {
            input.clone()
        }
    } else {
        input.clone()
    };

    let path = PathBuf::from(&expanded);

    // Determine the parent dir to scan and the prefix to filter by
    let (scan_dir, prefix) = if path.is_dir() && expanded.ends_with('/') {
        // User typed a complete directory with trailing slash — list its children
        (path.clone(), String::new())
    } else if path.is_dir() {
        // Complete directory without trailing slash — list children
        (path.clone(), String::new())
    } else {
        // Partial path — scan parent, filter by filename prefix
        let parent = path.parent().unwrap_or(&path).to_path_buf();
        let prefix = path
            .file_name()
            .map(|f| f.to_string_lossy().to_string())
            .unwrap_or_default();
        (parent, prefix)
    };

    let mut entries: Vec<serde_json::Value> = Vec::new();

    let Ok(mut read_dir) = tokio::fs::read_dir(&scan_dir).await else {
        return Json(json!({
            "entries": entries,
            "parent": scan_dir.to_string_lossy(),
        }));
    };

    let prefix_lower = prefix.to_lowercase();

    while let Ok(Some(entry)) = read_dir.next_entry().await {
        let name = entry.file_name().to_string_lossy().to_string();

        // Skip hidden files unless user explicitly typed a dot prefix
        if name.starts_with('.') && !prefix.starts_with('.') {
            continue;
        }

        // Filter by prefix
        if !prefix.is_empty() && !name.to_lowercase().starts_with(&prefix_lower) {
            continue;
        }

        let Ok(file_type) = entry.file_type().await else {
            continue;
        };

        let is_dir = file_type.is_dir();
        let full_path = scan_dir.join(&name);

        entries.push(json!({
            "name": name,
            "path": full_path.to_string_lossy(),
            "is_dir": is_dir,
        }));

        // Limit results
        if entries.len() >= 50 {
            break;
        }
    }

    // Sort: directories first, then alphabetical
    entries.sort_by(|a, b| {
        let a_dir = a["is_dir"].as_bool().unwrap_or(false);
        let b_dir = b["is_dir"].as_bool().unwrap_or(false);
        match (a_dir, b_dir) {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            _ => {
                let a_name = a["name"].as_str().unwrap_or("");
                let b_name = b["name"].as_str().unwrap_or("");
                a_name.to_lowercase().cmp(&b_name.to_lowercase())
            }
        }
    });

    Json(json!({
        "entries": entries,
        "parent": scan_dir.to_string_lossy(),
    }))
}

// ---------------------------------------------------------------------------
// Autonomy metrics handler
// ---------------------------------------------------------------------------

async fn get_autonomy_metrics(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
) -> impl IntoResponse {
    match state
        .project_service
        .get_autonomy_metrics(&project_id)
        .await
    {
        Ok(metrics) => (StatusCode::OK, Json(metrics)).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("{e}") })),
        )
            .into_response(),
    }
}

// ---------------------------------------------------------------------------
// Autonomy audit handler
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct AuditQuery {
    #[serde(default = "default_audit_limit")]
    limit: usize,
}

fn default_audit_limit() -> usize {
    50
}

async fn get_autonomy_audit(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
    Query(query): Query<AuditQuery>,
) -> impl IntoResponse {
    let base_dir = state.project_service.base_dir();
    match crate::infrastructure::autonomy_audit::read_decisions(base_dir, &project_id, query.limit)
        .await
    {
        Ok(decisions) => (StatusCode::OK, Json(json!({ "decisions": decisions }))).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("{e}") })),
        )
            .into_response(),
    }
}

// ---------------------------------------------------------------------------
// Webhook intake handler
// ---------------------------------------------------------------------------

async fn webhook_intake(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
    Json(body): Json<
        crate::application::usecases::external_intake::webhook_handler::WebhookPayload,
    >,
) -> impl IntoResponse {
    use crate::application::usecases::external_intake::{task_mapper, webhook_handler};

    let event = webhook_handler::normalize_payload(&body);
    let task_params = match task_mapper::map_event_to_task(&event) {
        Some(params) => params,
        None => {
            return (
                StatusCode::OK,
                Json(json!({
                    "status": "skipped",
                    "reason": format!("Event type '{}' does not require a task", event.event_type),
                })),
            )
                .into_response();
        }
    };

    let base = default_base_dir();
    let dept_store = DepartmentStore::new(base.clone());
    let departments = match dept_store.list_departments(&project_id).await {
        Ok(d) => d,
        Err(e) => {
            error!("Failed to list departments: {e}");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "Failed to list departments" })),
            )
                .into_response();
        }
    };

    if departments.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "No departments in project" })),
        )
            .into_response();
    }

    // Pick first department (simple strategy)
    let dept = &departments[0];
    let agent_store = AgentStore::new(base.clone());
    let agents = agent_store
        .list_agents(&project_id, &dept.id)
        .await
        .unwrap_or_default();
    if agents.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "No agents in department" })),
        )
            .into_response();
    }
    let agent = &agents[0];

    let priority = match task_params.priority.as_str() {
        "high" | "critical" => crate::domain::project::task::TaskPriority::High,
        "low" => crate::domain::project::task::TaskPriority::Low,
        _ => crate::domain::project::task::TaskPriority::Normal,
    };

    let task = Task {
        id: uuid::Uuid::new_v4().to_string(),
        project_id: project_id.clone(),
        department_id: dept.id.clone(),
        proposal_id: None,
        assigned_agent_id: agent.id.clone(),
        title: task_params.title,
        description: task_params.description,
        status: TaskStatus::Queued,
        priority,
        result: None,
        created_at: Utc::now(),
        started_at: None,
        completed_at: None,
        retry_count: 0,
        max_retries: 1,
        retry_context: None,
        interactions: vec![],
        continuation_count: 0,
        tags: task_params.tags,
        category: task_params.category,
        depends_on: vec![],
        blocked_reason: None,
        blocked_at: None,
        block_timeout_minutes: 60,
    };

    let task_store = TaskStore::new(base);
    if let Err(e) = task_store.save_task(&task).await {
        error!("Failed to save webhook task: {e}");
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "Failed to create task" })),
        )
            .into_response();
    }

    // Auto-execute based on project policy
    let should_auto_execute = {
        let project_store = ProjectStore::new(default_base_dir());
        if let Ok(Some(project)) = project_store.get_project(&project_id).await {
            let policy = &project.settings.auto_execution_policy;
            let task_cat = task.category.as_deref();
            task_cat
                .map(|c| policy.allowed_categories.iter().any(|ac| ac == c))
                .unwrap_or(false)
        } else {
            false
        }
    };

    if should_auto_execute {
        let dept_id = dept.id.clone();
        let pid = project_id.clone();
        let svc = state.project_service.clone();
        tokio::spawn(async move {
            if let Err(e) = svc.execute_next_task(&pid, &dept_id).await {
                tracing::warn!(error = %e, "webhook auto-execution failed");
            }
        });
    }

    (
        StatusCode::CREATED,
        Json(json!({
            "status": if should_auto_execute { "task_created_auto_executing" } else { "task_created" },
            "task_id": task.id,
            "department_id": dept.id,
            "agent_id": agent.id,
            "event_type": event.event_type,
            "auto_execute": should_auto_execute,
        })),
    )
        .into_response()
}

// ---------------------------------------------------------------------------
// Cost tracking handlers
// ---------------------------------------------------------------------------

async fn get_costs(Path(project_id): Path<String>) -> impl IntoResponse {
    let base = default_base_dir();
    let tracker = crate::infrastructure::cost_tracker::CostTracker::new(base);
    match tracker.get_summary(&project_id).await {
        Ok(summary) => (StatusCode::OK, Json(json!(summary))).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("{e}") })),
        )
            .into_response(),
    }
}

async fn get_costs_by_department(Path(project_id): Path<String>) -> impl IntoResponse {
    let base = default_base_dir();
    let tracker = crate::infrastructure::cost_tracker::CostTracker::new(base);
    match tracker.get_by_department(&project_id).await {
        Ok(costs) => (StatusCode::OK, Json(json!(costs))).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("{e}") })),
        )
            .into_response(),
    }
}

async fn get_costs_by_model(Path(project_id): Path<String>) -> impl IntoResponse {
    let base = default_base_dir();
    let tracker = crate::infrastructure::cost_tracker::CostTracker::new(base);
    match tracker.get_by_model(&project_id).await {
        Ok(costs) => (StatusCode::OK, Json(json!(costs))).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("{e}") })),
        )
            .into_response(),
    }
}

// ---------------------------------------------------------------------------
// GitHub integration handlers
// ---------------------------------------------------------------------------

async fn configure_github(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
    Json(config): Json<crate::domain::project::entities::GitHubConfig>,
) -> impl IntoResponse {
    let base = default_base_dir();
    let store = ProjectStore::new(base);
    let project = match store.get_project(&project_id).await {
        Ok(Some(p)) => p,
        Ok(None) => {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({ "error": "Project not found" })),
            )
                .into_response();
        }
        Err(e) => {
            error!("Failed to get project: {e}");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("{e}") })),
            )
                .into_response();
        }
    };

    let mut updated = project;
    updated.settings.github_config = Some(config);
    updated.updated_at = Utc::now();

    if let Err(e) = store.save_project(&updated).await {
        error!("Failed to save project with GitHub config: {e}");
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("{e}") })),
        )
            .into_response();
    }

    // Start GitHub polling loop
    state.project_service.start_github_polling(&project_id);

    (
        StatusCode::OK,
        Json(json!({
            "status": "configured",
            "repo": updated.settings.github_config.as_ref().map(|c| &c.repo),
            "polling": "started",
        })),
    )
        .into_response()
}

// ---------------------------------------------------------------------------
// Benchmark API
// ---------------------------------------------------------------------------

async fn list_benchmark_results(Path(project_id): Path<String>) -> impl IntoResponse {
    let base = default_base_dir();
    let results_dir = base
        .join("projects")
        .join(&project_id)
        .join("benchmark-results");

    if !results_dir.exists() {
        return (StatusCode::OK, Json(json!({ "runs": [] }))).into_response();
    }

    let mut runs = Vec::new();
    if let Ok(mut entries) = tokio::fs::read_dir(&results_dir).await {
        while let Ok(Some(entry)) = entries.next_entry().await {
            if entry.path().is_dir() {
                let run_id = entry.file_name().to_string_lossy().to_string();
                let summary_path = entry.path().join("summary.json");
                let summary = if summary_path.exists() {
                    tokio::fs::read_to_string(&summary_path)
                        .await
                        .ok()
                        .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
                } else {
                    None
                };
                runs.push(json!({
                    "run_id": run_id,
                    "summary": summary,
                }));
            }
        }
    }

    runs.sort_by(|a, b| {
        let a_id = a["run_id"].as_str().unwrap_or("");
        let b_id = b["run_id"].as_str().unwrap_or("");
        b_id.cmp(a_id) // newest first
    });

    (StatusCode::OK, Json(json!({ "runs": runs }))).into_response()
}

async fn get_benchmark_result(
    Path((project_id, run_id)): Path<(String, String)>,
) -> impl IntoResponse {
    let base = default_base_dir();
    let run_dir = base
        .join("projects")
        .join(&project_id)
        .join("benchmark-results")
        .join(&run_id);

    if !run_dir.exists() {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Benchmark run not found" })),
        )
            .into_response();
    }

    let mut result = json!({ "run_id": run_id });

    // Read summary
    let summary_path = run_dir.join("summary.json");
    if summary_path.exists() {
        if let Ok(content) = tokio::fs::read_to_string(&summary_path).await {
            if let Ok(summary) = serde_json::from_str::<serde_json::Value>(&content) {
                result["summary"] = summary;
            }
        }
    }

    // Read individual results
    let results_path = run_dir.join("results.json");
    if results_path.exists() {
        if let Ok(content) = tokio::fs::read_to_string(&results_path).await {
            if let Ok(results) = serde_json::from_str::<serde_json::Value>(&content) {
                result["results"] = results;
            }
        }
    }

    (StatusCode::OK, Json(result)).into_response()
}

// ---------------------------------------------------------------------------
// Shadow Mode API
// ---------------------------------------------------------------------------

async fn list_shadow_results(Path(project_id): Path<String>) -> impl IntoResponse {
    let base = default_base_dir();
    match crate::application::usecases::task_execution::shadow_executor::read_shadow_results(
        &base,
        &project_id,
    )
    .await
    {
        Ok(results) => (StatusCode::OK, Json(json!({ "results": results }))).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("{e}") })),
        )
            .into_response(),
    }
}

async fn get_shadow_stats(Path(project_id): Path<String>) -> impl IntoResponse {
    let base = default_base_dir();
    match crate::application::usecases::task_execution::shadow_executor::read_shadow_results(
        &base,
        &project_id,
    )
    .await
    {
        Ok(results) => {
            let total = results.len() as u64;
            let avg_quality = if total > 0 {
                results.iter().map(|r| r.quality_score).sum::<f64>() / total as f64
            } else {
                0.0
            };
            let avg_latency = if total > 0 {
                results.iter().map(|r| r.shadow_duration_ms).sum::<u64>() as f64 / total as f64
            } else {
                0.0
            };

            // Per-model breakdown
            let mut by_model: std::collections::HashMap<String, (f64, u64, u64)> =
                std::collections::HashMap::new();
            for r in &results {
                let entry = by_model.entry(r.shadow_model.clone()).or_default();
                entry.0 += r.quality_score;
                entry.1 += r.shadow_duration_ms;
                entry.2 += 1;
            }
            let models: Vec<_> = by_model
                .into_iter()
                .map(|(model, (quality_sum, latency_sum, count))| {
                    json!({
                        "model": model,
                        "avg_quality": quality_sum / count as f64,
                        "avg_latency_ms": latency_sum as f64 / count as f64,
                        "count": count,
                    })
                })
                .collect();

            (
                StatusCode::OK,
                Json(json!({
                    "total_runs": total,
                    "avg_quality": avg_quality,
                    "avg_latency_ms": avg_latency,
                    "by_model": models,
                })),
            )
                .into_response()
        }
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("{e}") })),
        )
            .into_response(),
    }
}

// ---------------------------------------------------------------------------
// Shadow Recommendations API
// ---------------------------------------------------------------------------

async fn get_shadow_recommendations(Path(project_id): Path<String>) -> impl IntoResponse {
    let base = default_base_dir();

    // Read shadow results and current routing
    let results =
        match crate::application::usecases::task_execution::shadow_executor::read_shadow_results(
            &base,
            &project_id,
        )
        .await
        {
            Ok(r) => r,
            Err(e) => {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": format!("{e}") })),
                )
                    .into_response();
            }
        };

    let store = ProjectStore::new(base.clone());
    let routing = match store.get_project(&project_id).await {
        Ok(Some(p)) => p.settings.model_routing,
        _ => std::collections::HashMap::new(),
    };

    // Generate fresh recommendations
    let new_recs = crate::application::usecases::task_execution::routing_recommendation::generate_recommendations(
        &results, &routing,
    );

    // Merge with existing (preserve Applied/Dismissed statuses)
    let existing =
        crate::application::usecases::task_execution::routing_recommendation::read_recommendations(
            &base,
            &project_id,
        )
        .await
        .unwrap_or_default();

    let mut merged = Vec::new();
    for rec in &new_recs {
        // Check if we already have a recommendation for this category+model pair
        if let Some(existing_rec) = existing.iter().find(|e| {
            e.category == rec.category
                && e.recommended_model == rec.recommended_model
                && e.status != crate::application::usecases::task_execution::routing_recommendation::RecommendationStatus::Pending
        }) {
            merged.push(existing_rec.clone());
        } else {
            merged.push(rec.clone());
        }
    }
    // Also keep non-pending existing recs
    for e in &existing {
        if e.status != crate::application::usecases::task_execution::routing_recommendation::RecommendationStatus::Pending
            && !merged.iter().any(|m| m.id == e.id)
        {
            merged.push(e.clone());
        }
    }

    let _ =
        crate::application::usecases::task_execution::routing_recommendation::save_recommendations(
            &base,
            &project_id,
            &merged,
        )
        .await;

    (StatusCode::OK, Json(json!({ "recommendations": merged }))).into_response()
}

async fn apply_shadow_recommendation(
    Path((project_id, rec_id)): Path<(String, String)>,
) -> impl IntoResponse {
    let base = default_base_dir();

    // Find the recommendation
    let recs = match crate::application::usecases::task_execution::routing_recommendation::read_recommendations(
        &base, &project_id,
    )
    .await
    {
        Ok(r) => r,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("{e}") })),
            )
                .into_response();
        }
    };

    let rec = match recs.iter().find(|r| r.id == rec_id) {
        Some(r) => r.clone(),
        None => {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({ "error": "Recommendation not found" })),
            )
                .into_response();
        }
    };

    // Apply recommendation to project routing
    let store = ProjectStore::new(base.clone());
    match store.get_project(&project_id).await {
        Ok(Some(mut p)) => {
            crate::application::usecases::task_execution::routing_recommendation::apply_recommendation_to_settings(
                &mut p.settings,
                &rec,
            );
            if let Err(e) = store.save_project(&p).await {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": format!("{e}") })),
                )
                    .into_response();
            }
            // Update recommendation status
            let _ = crate::application::usecases::task_execution::routing_recommendation::update_recommendation_status(
                &base, &project_id, &rec.id,
                crate::application::usecases::task_execution::routing_recommendation::RecommendationStatus::Applied,
            ).await;
            (
                StatusCode::OK,
                Json(json!({ "status": "applied", "recommendation": rec })),
            )
                .into_response()
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Project not found" })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("{e}") })),
        )
            .into_response(),
    }
}

async fn dismiss_shadow_recommendation(
    Path((project_id, rec_id)): Path<(String, String)>,
) -> impl IntoResponse {
    let base = default_base_dir();

    match crate::application::usecases::task_execution::routing_recommendation::update_recommendation_status(
        &base,
        &project_id,
        &rec_id,
        crate::application::usecases::task_execution::routing_recommendation::RecommendationStatus::Dismissed,
    )
    .await
    {
        Ok(Some(rec)) => (StatusCode::OK, Json(json!({ "status": "dismissed", "recommendation": rec }))).into_response(),
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Recommendation not found" })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("{e}") })),
        )
            .into_response(),
    }
}

async fn promote_shadow(Path((project_id, category)): Path<(String, String)>) -> impl IntoResponse {
    let base = default_base_dir();
    let store = ProjectStore::new(base);
    match store.get_project(&project_id).await {
        Ok(Some(mut p)) => {
            if let Some(rule) = p.settings.model_routing.get_mut(&category) {
                if let Some(ref shadow_model) = rule.fallback_model {
                    let old_primary = rule.preferred_model.clone();
                    rule.preferred_model = shadow_model.clone();
                    rule.fallback_model = Some(old_primary);
                } else {
                    return (
                        StatusCode::BAD_REQUEST,
                        Json(json!({ "error": "No fallback/shadow model to promote" })),
                    )
                        .into_response();
                }
            } else {
                return (
                    StatusCode::NOT_FOUND,
                    Json(json!({ "error": "Routing category not found" })),
                )
                    .into_response();
            }
            if let Err(e) = store.save_project(&p).await {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": format!("{e}") })),
                )
                    .into_response();
            }
            (
                StatusCode::OK,
                Json(json!({ "routing": p.settings.model_routing })),
            )
                .into_response()
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Project not found" })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("{e}") })),
        )
            .into_response(),
    }
}

// ---------------------------------------------------------------------------
// Provider Health + Model Routing API
// ---------------------------------------------------------------------------

async fn get_provider_health(
    Path(project_id): Path<String>,
    State(state): State<AppState>,
) -> impl IntoResponse {
    let _ = project_id;
    let statuses = state
        .project_service
        .health_checker()
        .get_all_statuses()
        .await;
    let circuit_breaker = state
        .project_service
        .health_checker()
        .get_circuit_statuses()
        .await;
    (
        StatusCode::OK,
        Json(json!({ "statuses": statuses, "circuit_breaker": circuit_breaker })),
    )
        .into_response()
}

async fn trigger_health_check(
    Path(project_id): Path<String>,
    State(state): State<AppState>,
) -> impl IntoResponse {
    let _ = project_id;
    state.project_service.health_checker().check_all().await;
    let statuses = state
        .project_service
        .health_checker()
        .get_all_statuses()
        .await;
    (StatusCode::OK, Json(json!({ "statuses": statuses }))).into_response()
}

async fn reset_provider_circuit(
    Path((project_id, provider_name)): Path<(String, String)>,
    State(state): State<AppState>,
) -> impl IntoResponse {
    let _ = project_id;
    state
        .project_service
        .health_checker()
        .reset_circuit(&provider_name)
        .await;
    let statuses = state
        .project_service
        .health_checker()
        .get_circuit_statuses()
        .await;
    (StatusCode::OK, Json(json!({ "message": format!("Circuit for '{}' reset to Closed", provider_name), "circuit_breaker": statuses }))).into_response()
}

async fn get_model_routing(Path(project_id): Path<String>) -> impl IntoResponse {
    let base = default_base_dir();
    let store = ProjectStore::new(base);
    match store.get_project(&project_id).await {
        Ok(Some(p)) => (
            StatusCode::OK,
            Json(json!({ "routing": p.settings.model_routing })),
        )
            .into_response(),
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Project not found" })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("{e}") })),
        )
            .into_response(),
    }
}

async fn upsert_model_routing(
    Path((project_id, category)): Path<(String, String)>,
    Json(rule): Json<crate::domain::project::entities::ModelRoutingRule>,
) -> impl IntoResponse {
    let base = default_base_dir();
    let store = ProjectStore::new(base);
    match store.get_project(&project_id).await {
        Ok(Some(mut p)) => {
            p.settings.model_routing.insert(category.clone(), rule);
            if let Err(e) = store.save_project(&p).await {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": format!("{e}") })),
                )
                    .into_response();
            }
            (
                StatusCode::OK,
                Json(json!({ "routing": p.settings.model_routing })),
            )
                .into_response()
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Project not found" })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("{e}") })),
        )
            .into_response(),
    }
}

async fn delete_model_routing(
    Path((project_id, category)): Path<(String, String)>,
) -> impl IntoResponse {
    let base = default_base_dir();
    let store = ProjectStore::new(base);
    match store.get_project(&project_id).await {
        Ok(Some(mut p)) => {
            p.settings.model_routing.remove(&category);
            if let Err(e) = store.save_project(&p).await {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": format!("{e}") })),
                )
                    .into_response();
            }
            (
                StatusCode::OK,
                Json(json!({ "routing": p.settings.model_routing })),
            )
                .into_response()
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Project not found" })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("{e}") })),
        )
            .into_response(),
    }
}

// ---------------------------------------------------------------------------
// Integration Plugin API
// ---------------------------------------------------------------------------

async fn list_integration_catalog(Path(_project_id): Path<String>) -> impl IntoResponse {
    let catalog = crate::domain::project::integration::integration_catalog();
    (StatusCode::OK, Json(json!({ "catalog": catalog }))).into_response()
}

async fn list_integrations(Path(project_id): Path<String>) -> impl IntoResponse {
    let base = default_base_dir();
    let store =
        crate::adapters::outbound::persistence::integration_store::IntegrationStore::new(base);
    match store.list_integrations(&project_id).await {
        Ok(integrations) => (
            StatusCode::OK,
            Json(json!({ "integrations": integrations })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("{e}") })),
        )
            .into_response(),
    }
}

async fn get_integration(
    Path((project_id, integration_id)): Path<(String, String)>,
) -> impl IntoResponse {
    let base = default_base_dir();
    let store =
        crate::adapters::outbound::persistence::integration_store::IntegrationStore::new(base);
    match store.get_integration(&project_id, &integration_id).await {
        Ok(Some(integration)) => (StatusCode::OK, Json(json!(integration))).into_response(),
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Integration not found" })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("{e}") })),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
struct InstallIntegrationRequest {
    kind: String,
    display_name: Option<String>,
    #[serde(default)]
    config: serde_json::Value,
}

async fn install_integration(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
    Json(req): Json<InstallIntegrationRequest>,
) -> impl IntoResponse {
    use crate::domain::project::integration::*;

    let kind = match req.kind.as_str() {
        "github" => IntegrationKind::Github,
        "gitlab" => IntegrationKind::Gitlab,
        "slack" => IntegrationKind::Slack,
        "jira" => IntegrationKind::Jira,
        "linear" => IntegrationKind::Linear,
        "discord" => IntegrationKind::Discord,
        other => IntegrationKind::Custom(other.to_string()),
    };

    let display_name = req.display_name.unwrap_or_else(|| {
        integration_catalog()
            .iter()
            .find(|e| e.kind == kind)
            .map(|e| e.display_name.clone())
            .unwrap_or_else(|| req.kind.clone())
    });

    let now = chrono::Utc::now();
    let integration = Integration {
        id: format!(
            "int-{}-{}",
            kind.as_str(),
            uuid::Uuid::new_v4()
                .to_string()
                .split('-')
                .next()
                .unwrap_or("x")
        ),
        project_id: project_id.clone(),
        kind: kind.clone(),
        display_name,
        status: if req.config.is_null() || req.config == serde_json::json!({}) {
            IntegrationStatus::Installed
        } else {
            IntegrationStatus::Active
        },
        config: req.config.clone(),
        error_message: None,
        installed_at: now,
        updated_at: now,
    };

    let base = default_base_dir();
    let store =
        crate::adapters::outbound::persistence::integration_store::IntegrationStore::new(base);
    if let Err(e) = store.save_integration(&integration).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("{e}") })),
        )
            .into_response();
    }

    // Auto-start GitHub polling if GitHub integration with config
    if kind == IntegrationKind::Github && integration.status == IntegrationStatus::Active {
        start_github_from_integration(&state, &project_id, &req.config).await;
    }

    (StatusCode::CREATED, Json(json!(integration))).into_response()
}

#[derive(Deserialize)]
struct UpdateIntegrationRequest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    config: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    display_name: Option<String>,
}

async fn update_integration(
    State(state): State<AppState>,
    Path((project_id, integration_id)): Path<(String, String)>,
    Json(req): Json<UpdateIntegrationRequest>,
) -> impl IntoResponse {
    let base = default_base_dir();
    let store =
        crate::adapters::outbound::persistence::integration_store::IntegrationStore::new(base);

    let mut integration = match store.get_integration(&project_id, &integration_id).await {
        Ok(Some(i)) => i,
        Ok(None) => {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({ "error": "Integration not found" })),
            )
                .into_response();
        }
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("{e}") })),
            )
                .into_response();
        }
    };

    if let Some(config) = req.config {
        integration.config = config;
    }
    if let Some(name) = req.display_name {
        integration.display_name = name;
    }
    integration.updated_at = chrono::Utc::now();

    if let Err(e) = store.save_integration(&integration).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("{e}") })),
        )
            .into_response();
    }

    // Re-start GitHub polling if config updated
    if integration.kind == crate::domain::project::integration::IntegrationKind::Github
        && integration.status == crate::domain::project::integration::IntegrationStatus::Active
    {
        start_github_from_integration(&state, &project_id, &integration.config).await;
    }

    (StatusCode::OK, Json(json!(integration))).into_response()
}

async fn uninstall_integration(
    Path((project_id, integration_id)): Path<(String, String)>,
) -> impl IntoResponse {
    let base = default_base_dir();
    let store =
        crate::adapters::outbound::persistence::integration_store::IntegrationStore::new(base);

    match store.delete_integration(&project_id, &integration_id).await {
        Ok(true) => (
            StatusCode::OK,
            Json(json!({ "status": "uninstalled", "integration_id": integration_id })),
        )
            .into_response(),
        Ok(false) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Integration not found" })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("{e}") })),
        )
            .into_response(),
    }
}

async fn activate_integration(
    State(state): State<AppState>,
    Path((project_id, integration_id)): Path<(String, String)>,
) -> impl IntoResponse {
    let base = default_base_dir();
    let store =
        crate::adapters::outbound::persistence::integration_store::IntegrationStore::new(base);

    let mut integration = match store.get_integration(&project_id, &integration_id).await {
        Ok(Some(i)) => i,
        Ok(None) => {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({ "error": "Integration not found" })),
            )
                .into_response();
        }
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("{e}") })),
            )
                .into_response();
        }
    };

    integration.status = crate::domain::project::integration::IntegrationStatus::Active;
    integration.error_message = None;
    integration.updated_at = chrono::Utc::now();

    if let Err(e) = store.save_integration(&integration).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("{e}") })),
        )
            .into_response();
    }

    // Start side effects
    if integration.kind == crate::domain::project::integration::IntegrationKind::Github {
        start_github_from_integration(&state, &project_id, &integration.config).await;
    }

    (StatusCode::OK, Json(json!(integration))).into_response()
}

async fn pause_integration(
    Path((project_id, integration_id)): Path<(String, String)>,
) -> impl IntoResponse {
    let base = default_base_dir();
    let store =
        crate::adapters::outbound::persistence::integration_store::IntegrationStore::new(base);

    let mut integration = match store.get_integration(&project_id, &integration_id).await {
        Ok(Some(i)) => i,
        Ok(None) => {
            return (
                StatusCode::NOT_FOUND,
                Json(json!({ "error": "Integration not found" })),
            )
                .into_response();
        }
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": format!("{e}") })),
            )
                .into_response();
        }
    };

    integration.status = crate::domain::project::integration::IntegrationStatus::Paused;
    integration.updated_at = chrono::Utc::now();

    if let Err(e) = store.save_integration(&integration).await {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("{e}") })),
        )
            .into_response();
    }

    (StatusCode::OK, Json(json!(integration))).into_response()
}

/// Helper: convert integration config JSON into GitHubConfig and start polling.
async fn start_github_from_integration(
    state: &AppState,
    project_id: &str,
    config: &serde_json::Value,
) {
    if let Ok(gh_config) =
        serde_json::from_value::<crate::domain::project::entities::GitHubConfig>(config.clone())
    {
        // Also save into project settings for backward compatibility
        let base = default_base_dir();
        let pstore = ProjectStore::new(base);
        if let Ok(Some(mut project)) = pstore.get_project(project_id).await {
            project.settings.github_config = Some(gh_config);
            project.updated_at = chrono::Utc::now();
            let _ = pstore.save_project(&project).await;
        }
        state.project_service.start_github_polling(project_id);
    }
}

async fn get_github_status(Path(project_id): Path<String>) -> impl IntoResponse {
    let base = default_base_dir();
    let store = ProjectStore::new(base);
    match store.get_project(&project_id).await {
        Ok(Some(project)) => {
            let configured = project.settings.github_config.is_some();
            let repo = project
                .settings
                .github_config
                .as_ref()
                .map(|c| c.repo.clone());
            let poll_interval = project
                .settings
                .github_config
                .as_ref()
                .map(|c| c.poll_interval_sec);
            let label_count = project
                .settings
                .github_config
                .as_ref()
                .map(|c| c.label_routing.len())
                .unwrap_or(0);

            (
                StatusCode::OK,
                Json(json!({
                    "configured": configured,
                    "repo": repo,
                    "poll_interval_sec": poll_interval,
                    "label_routing_count": label_count,
                })),
            )
                .into_response()
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Project not found" })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": format!("{e}") })),
        )
            .into_response(),
    }
}

// ---------------------------------------------------------------------------
// A/B Experiments
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct CreateExperimentRequest {
    name: String,
    category: String,
    model_a: String,
    model_b: String,
    #[serde(default = "default_traffic_split")]
    traffic_split: f64,
    #[serde(default)]
    auto_promote: bool,
}

fn default_traffic_split() -> f64 {
    0.5
}

async fn list_experiments(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
) -> impl IntoResponse {
    use crate::application::usecases::task_execution::ab_experiment;

    match ab_experiment::list_experiments(state.project_service.base_dir(), &project_id).await {
        Ok(experiments) => (StatusCode::OK, Json(json!({ "experiments": experiments }))),
        Err(e) => {
            error!("list experiments: {e}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": e.to_string() })),
            )
        }
    }
}

async fn create_experiment(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
    Json(req): Json<CreateExperimentRequest>,
) -> impl IntoResponse {
    use crate::application::usecases::task_execution::ab_experiment::{
        ABExperiment, ExperimentMetrics, ExperimentStatus,
    };

    let experiment = ABExperiment {
        id: uuid::Uuid::new_v4().to_string(),
        name: req.name,
        category: req.category,
        model_a: req.model_a,
        model_b: req.model_b,
        traffic_split: req.traffic_split.clamp(0.0, 1.0),
        status: ExperimentStatus::Draft,
        metrics: ExperimentMetrics::default(),
        created_at: Utc::now(),
        started_at: None,
        completed_at: None,
        auto_promote: req.auto_promote,
    };

    match crate::application::usecases::task_execution::ab_experiment::save_experiment(
        state.project_service.base_dir(),
        &project_id,
        &experiment,
    )
    .await
    {
        Ok(()) => (
            StatusCode::CREATED,
            Json(json!({ "experiment": experiment })),
        ),
        Err(e) => {
            error!("create experiment: {e}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": e.to_string() })),
            )
        }
    }
}

async fn get_experiment_detail(
    State(state): State<AppState>,
    Path((project_id, experiment_id)): Path<(String, String)>,
) -> impl IntoResponse {
    use crate::application::usecases::task_execution::ab_experiment;

    match ab_experiment::get_experiment(
        state.project_service.base_dir(),
        &project_id,
        &experiment_id,
    )
    .await
    {
        Ok(Some(mut exp)) => {
            // Recompute metrics on read
            let _ = ab_experiment::recompute_metrics(
                state.project_service.base_dir(),
                &project_id,
                &mut exp,
            )
            .await;
            {
                let total_samples = exp.metrics.total_tasks;
                let min_required: u64 = 60;
                let progress_pct =
                    ((total_samples as f64 / min_required as f64) * 100.0).min(100.0);
                let estimated_remaining = if total_samples < min_required {
                    min_required - total_samples
                } else {
                    0
                };
                (
                    StatusCode::OK,
                    Json(json!({
                        "experiment": exp,
                        "progress": {
                            "total_samples": total_samples,
                            "min_required": min_required,
                            "progress_pct": progress_pct,
                            "estimated_remaining": estimated_remaining,
                        }
                    })),
                )
            }
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Experiment not found" })),
        ),
        Err(e) => {
            error!("get experiment: {e}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": e.to_string() })),
            )
        }
    }
}

async fn start_experiment(
    State(state): State<AppState>,
    Path((project_id, experiment_id)): Path<(String, String)>,
) -> impl IntoResponse {
    use crate::application::usecases::task_execution::ab_experiment;

    match ab_experiment::get_experiment(
        state.project_service.base_dir(),
        &project_id,
        &experiment_id,
    )
    .await
    {
        Ok(Some(mut exp)) => {
            exp.status = ab_experiment::ExperimentStatus::Running;
            exp.started_at = Some(Utc::now());
            match ab_experiment::save_experiment(
                state.project_service.base_dir(),
                &project_id,
                &exp,
            )
            .await
            {
                Ok(()) => (StatusCode::OK, Json(json!({ "experiment": exp }))),
                Err(e) => (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": e.to_string() })),
                ),
            }
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Experiment not found" })),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        ),
    }
}

async fn stop_experiment(
    State(state): State<AppState>,
    Path((project_id, experiment_id)): Path<(String, String)>,
) -> impl IntoResponse {
    use crate::application::usecases::task_execution::ab_experiment;

    match ab_experiment::get_experiment(
        state.project_service.base_dir(),
        &project_id,
        &experiment_id,
    )
    .await
    {
        Ok(Some(mut exp)) => {
            exp.status = ab_experiment::ExperimentStatus::Completed;
            exp.completed_at = Some(Utc::now());
            let _ = ab_experiment::recompute_metrics(
                state.project_service.base_dir(),
                &project_id,
                &mut exp,
            )
            .await;
            match ab_experiment::save_experiment(
                state.project_service.base_dir(),
                &project_id,
                &exp,
            )
            .await
            {
                Ok(()) => (StatusCode::OK, Json(json!({ "experiment": exp }))),
                Err(e) => (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": e.to_string() })),
                ),
            }
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Experiment not found" })),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        ),
    }
}

async fn get_department_budget(
    State(state): State<AppState>,
    Path((project_id, dept_id)): Path<(String, String)>,
) -> impl IntoResponse {
    let store = crate::adapters::outbound::persistence::department_store::DepartmentStore::new(
        state.project_service.base_dir().clone(),
    );
    match store.get_department(&project_id, &dept_id).await {
        Ok(Some(dept)) => {
            let budget_config = dept.settings.budget_config.clone().unwrap_or_default();
            match state
                .project_service
                .cost_tracker()
                .check_department_budget(&project_id, &dept_id, &budget_config)
                .await
            {
                Ok(status) => (
                    StatusCode::OK,
                    Json(json!({
                        "budget_config": budget_config,
                        "status": status,
                    })),
                ),
                Err(e) => (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": e.to_string() })),
                ),
            }
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Department not found" })),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        ),
    }
}

async fn get_routing_analytics(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
) -> impl IntoResponse {
    // Use cost tracker's by_model breakdown for analytics
    match state
        .project_service
        .cost_tracker()
        .get_by_model(&project_id)
        .await
    {
        Ok(by_model) => {
            let analytics: Vec<serde_json::Value> = by_model
                .into_iter()
                .map(|m| {
                    json!({
                        "model": m.model_id,
                        "total_cost": m.cost_usd,
                        "avg_cost": if m.request_count > 0 { m.cost_usd / m.request_count as f64 } else { 0.0 },
                        "avg_latency_ms": m.avg_latency_ms,
                        "avg_quality": m.avg_quality,
                        "task_count": m.request_count,
                    })
                })
                .collect();
            (StatusCode::OK, Json(json!({ "analytics": analytics })))
        }
        Err(e) => {
            error!("routing analytics: {e}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": e.to_string() })),
            )
        }
    }
}

async fn toggle_auto_promote(
    State(state): State<AppState>,
    Path((project_id, experiment_id)): Path<(String, String)>,
) -> impl IntoResponse {
    use crate::application::usecases::task_execution::ab_experiment;

    match ab_experiment::get_experiment(
        state.project_service.base_dir(),
        &project_id,
        &experiment_id,
    )
    .await
    {
        Ok(Some(mut exp)) => {
            exp.auto_promote = !exp.auto_promote;
            match ab_experiment::save_experiment(
                state.project_service.base_dir(),
                &project_id,
                &exp,
            )
            .await
            {
                Ok(()) => (StatusCode::OK, Json(json!({ "experiment": exp }))),
                Err(e) => (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": e.to_string() })),
                ),
            }
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Experiment not found" })),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        ),
    }
}

async fn get_budget(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
) -> impl IntoResponse {
    let store = ProjectStore::new(state.project_service.base_dir().clone());
    match store.get_project(&project_id).await {
        Ok(Some(project)) => {
            let budget_config = project.settings.budget_config.clone().unwrap_or_default();
            match state
                .project_service
                .cost_tracker()
                .check_budget(&project_id, &budget_config)
                .await
            {
                Ok(status) => (
                    StatusCode::OK,
                    Json(json!({
                        "budget_config": budget_config,
                        "status": status,
                    })),
                ),
                Err(e) => (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": e.to_string() })) as Json<serde_json::Value>,
                ),
            }
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Project not found" })),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        ),
    }
}

async fn update_budget(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
    Json(budget): Json<crate::domain::project::entities::BudgetConfig>,
) -> impl IntoResponse {
    let store = ProjectStore::new(state.project_service.base_dir().clone());
    match store.get_project(&project_id).await {
        Ok(Some(mut project)) => {
            project.settings.budget_config = Some(budget);
            project.updated_at = Utc::now();
            match store.save_project(&project).await {
                Ok(()) => {
                    let budget_config = project.settings.budget_config.clone().unwrap_or_default();
                    match state
                        .project_service
                        .cost_tracker()
                        .check_budget(&project_id, &budget_config)
                        .await
                    {
                        Ok(status) => (
                            StatusCode::OK,
                            Json(json!({
                                "budget_config": budget_config,
                                "status": status,
                            })),
                        ),
                        Err(e) => (
                            StatusCode::INTERNAL_SERVER_ERROR,
                            Json(json!({ "error": e.to_string() })) as Json<serde_json::Value>,
                        ),
                    }
                }
                Err(e) => (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": e.to_string() })),
                ),
            }
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Project not found" })),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        ),
    }
}

#[derive(Deserialize)]
struct TimeseriesQuery {
    #[serde(default = "default_timeseries_days")]
    days: u32,
}

fn default_timeseries_days() -> u32 {
    30
}

async fn get_routing_timeseries(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
    Query(query): Query<TimeseriesQuery>,
) -> impl IntoResponse {
    let tracker = CostTracker::new(state.project_service.base_dir().to_path_buf());
    match tracker.get_time_series(&project_id, query.days).await {
        Ok(series) => (StatusCode::OK, Json(json!({ "series": series }))),
        Err(e) => {
            error!("get routing timeseries: {e}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": e.to_string() })),
            )
        }
    }
}

async fn rollback_recommendation(
    State(state): State<AppState>,
    Path((project_id, rec_id)): Path<(String, String)>,
) -> impl IntoResponse {
    use crate::application::usecases::task_execution::routing_recommendation as rr;

    let base_dir = state.project_service.base_dir();

    let records = match rr::read_applied_records(base_dir, &project_id).await {
        Ok(r) => r,
        Err(e) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": e.to_string() })),
            );
        }
    };

    let record = records
        .iter()
        .find(|r| r.recommendation_id == rec_id && r.reverted_at.is_none());
    let Some(record) = record else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Applied recommendation not found or already reverted" })),
        );
    };

    let store = ProjectStore::new(base_dir.to_path_buf());
    match store.get_project(&project_id).await {
        Ok(Some(mut proj)) => {
            rr::revert_recommendation_in_settings(&mut proj.settings, record);
            if let Err(e) = store.save_project(&proj).await {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": e.to_string() })),
                );
            }
            let _ = rr::mark_reverted(base_dir, &project_id, &rec_id).await;
            let _ = rr::update_recommendation_status(
                base_dir,
                &project_id,
                &rec_id,
                rr::RecommendationStatus::Pending,
            )
            .await;
            (StatusCode::OK, Json(json!({ "status": "reverted" })))
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Project not found" })),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        ),
    }
}

async fn get_applied_recommendations(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
) -> impl IntoResponse {
    use crate::application::usecases::task_execution::routing_recommendation as rr;

    match rr::read_applied_records(state.project_service.base_dir(), &project_id).await {
        Ok(records) => (StatusCode::OK, Json(json!({ "records": records }))),
        Err(e) => {
            error!("get applied recommendations: {e}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": e.to_string() })),
            )
        }
    }
}

// ---------------------------------------------------------------------------
// Routing Decisions (audit log)
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct RoutingDecisionsQuery {
    #[serde(default = "default_decision_limit")]
    limit: usize,
}

fn default_decision_limit() -> usize {
    50
}

async fn get_routing_decisions(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
    Query(query): Query<RoutingDecisionsQuery>,
) -> impl IntoResponse {
    use crate::infrastructure::routing_audit;
    match routing_audit::read_decisions(state.project_service.base_dir(), &project_id, query.limit)
        .await
    {
        Ok(decisions) => (StatusCode::OK, Json(json!({ "decisions": decisions }))),
        Err(e) => {
            error!("get routing decisions: {e}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": e.to_string() })),
            )
        }
    }
}

// ---------------------------------------------------------------------------
// Cost Estimation
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct CostEstimateQuery {
    model: String,
    description: String,
}

async fn get_cost_estimate(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
    Query(query): Query<CostEstimateQuery>,
) -> impl IntoResponse {
    let base = default_base_dir();
    let pstore = ProjectStore::new(base);
    let budget = match pstore.get_project(&project_id).await {
        Ok(Some(p)) => p.settings.budget_config,
        _ => None,
    };

    let tracker = state.project_service.cost_tracker();
    match tracker
        .estimate_task_cost(
            &project_id,
            &query.model,
            &query.description,
            budget.as_ref(),
        )
        .await
    {
        Ok(estimate) => (StatusCode::OK, Json(json!({ "estimate": estimate }))),
        Err(e) => {
            error!("cost estimate: {e}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": e.to_string() })),
            )
        }
    }
}

// ---------------------------------------------------------------------------
// Operations Summary
// ---------------------------------------------------------------------------

async fn get_operations_summary(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
) -> impl IntoResponse {
    use crate::application::usecases::task_execution::ab_experiment;
    use crate::application::usecases::task_execution::routing_recommendation;

    let base_dir = state.project_service.base_dir();
    let tracker = state.project_service.cost_tracker();

    // Budget usage
    let pstore = ProjectStore::new(default_base_dir());
    let project = pstore.get_project(&project_id).await.ok().flatten();
    let budget_usage_pct = if let Some(ref p) = project {
        if let Some(ref b) = p.settings.budget_config {
            tracker
                .check_budget(&project_id, b)
                .await
                .map(|s| s.usage_pct)
                .unwrap_or(0.0)
        } else {
            0.0
        }
    } else {
        0.0
    };

    // Average quality and cost from last 7 days
    let profiles = tracker
        .get_model_profiles(&project_id, 7)
        .await
        .unwrap_or_default();
    let (avg_quality_7d, avg_cost_7d) = if profiles.is_empty() {
        (0.0, 0.0)
    } else {
        let total_q: f64 = profiles.iter().map(|p| p.avg_quality).sum();
        let total_c: f64 = profiles.iter().map(|p| p.avg_cost).sum();
        let n = profiles.len() as f64;
        (total_q / n, total_c / n)
    };

    // Active experiments
    let active_experiments = ab_experiment::list_experiments(base_dir, &project_id)
        .await
        .unwrap_or_default()
        .iter()
        .filter(|e| e.status == ab_experiment::ExperimentStatus::Running)
        .count() as u64;

    // Pending recommendations
    let pending_recommendations =
        routing_recommendation::read_recommendations(base_dir, &project_id)
            .await
            .unwrap_or_default()
            .iter()
            .filter(|r| {
                matches!(
                    r.status,
                    routing_recommendation::RecommendationStatus::Pending
                )
            })
            .count() as u64;

    // Feature flags
    let optimizer_enabled = project
        .as_ref()
        .map_or(false, |p| p.settings.optimizer_enabled);
    let shadow_enabled = project.as_ref().map_or(false, |p| {
        p.settings.shadow_mode.as_ref().map_or(false, |s| s.enabled)
    });

    // Alerts
    let mut alerts: Vec<serde_json::Value> = Vec::new();
    if budget_usage_pct >= 1.0 {
        alerts.push(json!({ "severity": "critical", "message": "Monthly budget exceeded" }));
    } else if budget_usage_pct >= 0.8 {
        alerts.push(json!({ "severity": "warning", "message": format!("Budget at {:.0}% of limit", budget_usage_pct * 100.0) }));
    }
    if avg_quality_7d > 0.0 && avg_quality_7d < 0.5 {
        alerts.push(json!({ "severity": "warning", "message": format!("Average quality is low ({:.2})", avg_quality_7d) }));
    }
    if pending_recommendations > 3 {
        alerts.push(json!({ "severity": "info", "message": format!("{} pending routing recommendations", pending_recommendations) }));
    }

    (
        StatusCode::OK,
        Json(json!({
            "budget_usage_pct": budget_usage_pct,
            "avg_quality_7d": avg_quality_7d,
            "avg_cost_7d": avg_cost_7d,
            "active_experiments": active_experiments,
            "pending_recommendations": pending_recommendations,
            "optimizer_enabled": optimizer_enabled,
            "shadow_enabled": shadow_enabled,
            "alerts": alerts,
        })),
    )
}

// ---------------------------------------------------------------------------
// Department Model Routing
// ---------------------------------------------------------------------------

async fn get_dept_model_routing(
    Path((project_id, dept_id)): Path<(String, String)>,
) -> impl IntoResponse {
    let base = default_base_dir();
    let dstore = DepartmentStore::new(base);
    match dstore.get_department(&project_id, &dept_id).await {
        Ok(Some(dept)) => (
            StatusCode::OK,
            Json(json!({ "routing": dept.settings.model_routing })),
        ),
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Department not found" })),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        ),
    }
}

async fn upsert_dept_model_routing(
    Path((project_id, dept_id, category)): Path<(String, String, String)>,
    Json(rule): Json<crate::domain::project::entities::ModelRoutingRule>,
) -> impl IntoResponse {
    let base = default_base_dir();
    let dstore = DepartmentStore::new(base);
    match dstore.get_department(&project_id, &dept_id).await {
        Ok(Some(mut dept)) => {
            dept.settings.model_routing.insert(category.clone(), rule);
            dept.updated_at = Utc::now();
            match dstore.save_department(&dept).await {
                Ok(_) => (
                    StatusCode::OK,
                    Json(json!({ "status": "updated", "category": category })),
                ),
                Err(e) => (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": e.to_string() })),
                ),
            }
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Department not found" })),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        ),
    }
}

async fn delete_dept_model_routing(
    Path((project_id, dept_id, category)): Path<(String, String, String)>,
) -> impl IntoResponse {
    let base = default_base_dir();
    let dstore = DepartmentStore::new(base);
    match dstore.get_department(&project_id, &dept_id).await {
        Ok(Some(mut dept)) => {
            dept.settings.model_routing.remove(&category);
            dept.updated_at = Utc::now();
            match dstore.save_department(&dept).await {
                Ok(_) => (
                    StatusCode::OK,
                    Json(json!({ "status": "deleted", "category": category })),
                ),
                Err(e) => (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": e.to_string() })),
                ),
            }
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Department not found" })),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        ),
    }
}

// ---------------------------------------------------------------------------
// Task Timeline
// ---------------------------------------------------------------------------

async fn get_task_timeline(
    Path((project_id, dept_id, task_id)): Path<(String, String, String)>,
) -> impl IntoResponse {
    let base = default_base_dir();
    match crate::infrastructure::timeline_recorder::read_timeline(
        &base,
        &project_id,
        &dept_id,
        &task_id,
        100,
    )
    .await
    {
        Ok(events) => (StatusCode::OK, Json(json!(events))).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

// ---------------------------------------------------------------------------
// Agent Profile
// ---------------------------------------------------------------------------

async fn get_agent_profile(
    State(state): State<AppState>,
    Path((project_id, dept_id, agent_id)): Path<(String, String, String)>,
) -> impl IntoResponse {
    match state
        .project_service
        .learning()
        .build_agent_profile(&project_id, &dept_id, &agent_id)
        .await
    {
        Ok(profile) => (StatusCode::OK, Json(json!(profile))).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

// ---------------------------------------------------------------------------
// Routing Feedback
// ---------------------------------------------------------------------------

async fn get_routing_feedback(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
) -> impl IntoResponse {
    match state
        .project_service
        .learning()
        .compute_routing_feedback(&project_id)
        .await
    {
        Ok(feedback) => (StatusCode::OK, Json(json!(feedback))).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

// ---------------------------------------------------------------------------
// E-5: Self-evolution analysis
// ---------------------------------------------------------------------------

async fn get_evolution_analysis(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
) -> impl IntoResponse {
    match state
        .project_service
        .monitoring()
        .auto_analyze_performance(&project_id)
        .await
    {
        Ok(analysis) => (StatusCode::OK, Json(json!(analysis))).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

// ---------------------------------------------------------------------------
// Alerts
// ---------------------------------------------------------------------------

async fn list_alerts(
    Path(project_id): Path<String>,
    Query(query): Query<AlertsQuery>,
) -> impl IntoResponse {
    let base = default_base_dir();
    let include_acked = query.include_acknowledged.unwrap_or(false);
    let limit = query.limit.unwrap_or(50);
    match crate::infrastructure::anomaly_detector::read_alerts(
        &base,
        &project_id,
        include_acked,
        limit,
    )
    .await
    {
        Ok(alerts) => (StatusCode::OK, Json(json!(AlertListResponse { alerts }))).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

async fn acknowledge_alert(
    Path((project_id, alert_id)): Path<(String, String)>,
) -> impl IntoResponse {
    let base = default_base_dir();
    match crate::infrastructure::anomaly_detector::acknowledge_alert(&base, &project_id, &alert_id)
        .await
    {
        Ok(true) => (
            StatusCode::OK,
            Json(json!({ "status": "acknowledged", "alert_id": alert_id })),
        ),
        Ok(false) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Alert not found or already acknowledged" })),
        ),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        ),
    }
}

async fn run_anomaly_detection(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
) -> impl IntoResponse {
    use crate::adapters::outbound::persistence::department_store::DepartmentStore;
    use crate::adapters::outbound::persistence::episode_store::EpisodeStore;
    use crate::infrastructure::anomaly_detector;

    let base = state.project_service.base_dir().clone();
    let dept_store = DepartmentStore::new(default_base_dir());
    let ep_store = EpisodeStore::new(default_base_dir());
    let proj_store = ProjectStore::new(default_base_dir());
    let departments = dept_store
        .list_departments(&project_id)
        .await
        .unwrap_or_default();
    let episodes = ep_store
        .list_all_project_episodes(&project_id)
        .await
        .unwrap_or_default();

    // D-12: Fetch budget info for burn rate detection
    let (budget_limit, current_cost) = {
        let monthly_total = state
            .project_service
            .cost_tracker()
            .get_monthly_total(&project_id)
            .await
            .unwrap_or(0.0);
        let limit = proj_store
            .get_project(&project_id)
            .await
            .ok()
            .flatten()
            .and_then(|p| p.settings.budget_config)
            .and_then(|b| b.monthly_limit_usd);
        (limit, monthly_total)
    };

    let new_alerts = anomaly_detector::detect_anomalies(
        &base,
        &project_id,
        &departments,
        &episodes,
        budget_limit,
        current_cost,
    )
    .await;
    let mut recorded = 0;
    for alert in &new_alerts {
        if anomaly_detector::record_alert(&base, alert).await.is_ok() {
            recorded += 1;
            // Broadcast WS event
            let ws_event = serde_json::json!({
                "type": "alert:new",
                "projectId": project_id,
                "alertId": alert.id,
                "alertType": alert.alert_type.to_string(),
                "severity": alert.severity.to_string(),
                "title": alert.title,
            });
            let _ = state.project_service.ws_sender().send(ws_event.to_string());
        }
    }

    (
        StatusCode::OK,
        Json(json!({
            "detected": new_alerts.len(),
            "recorded": recorded,
            "alerts": new_alerts,
        })),
    )
}

// ---------------------------------------------------------------------------
// Workflow Templates
// ---------------------------------------------------------------------------

async fn list_workflow_templates(Path(project_id): Path<String>) -> impl IntoResponse {
    let base = default_base_dir();
    let store = WorkflowTemplateStore::new(base);
    match store.list_templates(&project_id).await {
        Ok(templates) => (
            StatusCode::OK,
            Json(json!(WorkflowTemplateListResponse { templates })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

async fn create_workflow_template(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
    Json(body): Json<CreateWorkflowTemplateRequest>,
) -> impl IntoResponse {
    use crate::domain::project::task::TaskPriority;
    use crate::domain::project::workflow_template::TemplateStep;

    let steps: Vec<TemplateStep> = body
        .steps
        .into_iter()
        .map(|s| TemplateStep {
            title_pattern: s.title_pattern,
            description_pattern: s.description_pattern,
            department_id: s.department_id,
            category: s.category,
            priority: s.priority.unwrap_or(TaskPriority::Normal),
            depends_on_step: s.depends_on_step,
        })
        .collect();

    match state
        .project_service
        .create_workflow_template(&project_id, body.name, body.description, steps)
        .await
    {
        Ok(template) => (StatusCode::CREATED, Json(json!(template))).into_response(),
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

async fn get_workflow_template(
    Path((project_id, template_id)): Path<(String, String)>,
) -> impl IntoResponse {
    let store = WorkflowTemplateStore::new(default_base_dir());
    match store.get_template(&project_id, &template_id).await {
        Ok(Some(template)) => (StatusCode::OK, Json(json!(template))).into_response(),
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Template not found" })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

async fn delete_workflow_template(
    Path((project_id, template_id)): Path<(String, String)>,
) -> impl IntoResponse {
    let store = WorkflowTemplateStore::new(default_base_dir());
    match store.delete_template(&project_id, &template_id).await {
        Ok(_) => (StatusCode::OK, Json(json!({ "status": "deleted" }))),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        ),
    }
}

async fn execute_workflow_template(
    State(state): State<AppState>,
    Path((project_id, template_id)): Path<(String, String)>,
    Json(body): Json<ExecuteWorkflowRequest>,
) -> impl IntoResponse {
    match state
        .project_service
        .execute_workflow_template(&project_id, &template_id, &body.variables)
        .await
    {
        Ok(results) => {
            let tasks_created: Vec<TaskAssignment> = results
                .iter()
                .map(|(task, dept_name, agent_name)| TaskAssignment {
                    task_id: task.id.clone(),
                    department_id: task.department_id.clone(),
                    department_name: dept_name.clone(),
                    agent_id: task.assigned_agent_id.clone(),
                    agent_name: agent_name.clone(),
                    title: task.title.clone(),
                })
                .collect();
            (
                StatusCode::CREATED,
                Json(json!(ExecuteWorkflowResponse {
                    template_id: template_id.clone(),
                    tasks_created,
                })),
            )
                .into_response()
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

// ---------------------------------------------------------------------------
// Health Reports
// ---------------------------------------------------------------------------

async fn list_health_reports(
    Path(project_id): Path<String>,
    Query(query): Query<HealthReportsQuery>,
) -> impl IntoResponse {
    let base = default_base_dir();
    let limit = query.limit.unwrap_or(20);
    match crate::infrastructure::health_reporter::list_reports(&base, &project_id, limit).await {
        Ok(reports) => (StatusCode::OK, Json(json!({ "reports": reports }))).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

async fn generate_health_report(
    State(state): State<AppState>,
    Path(project_id): Path<String>,
) -> impl IntoResponse {
    use crate::adapters::outbound::persistence::agent_store::AgentStore;
    use crate::adapters::outbound::persistence::department_store::DepartmentStore;
    use crate::adapters::outbound::persistence::episode_store::EpisodeStore;
    use crate::infrastructure::anomaly_detector;

    let base = state.project_service.base_dir().clone();
    let dept_store = DepartmentStore::new(default_base_dir());
    let agent_store = AgentStore::new(default_base_dir());
    let ep_store = EpisodeStore::new(default_base_dir());
    let departments = dept_store
        .list_departments(&project_id)
        .await
        .unwrap_or_default();
    let episodes = ep_store
        .list_all_project_episodes(&project_id)
        .await
        .unwrap_or_default();

    let active_alerts = anomaly_detector::read_alerts(&base, &project_id, false, 0)
        .await
        .unwrap_or_default();

    let mut total_agents = 0u32;
    for dept in &departments {
        total_agents += agent_store
            .list_agents(&project_id, &dept.id)
            .await
            .map(|a| a.len() as u32)
            .unwrap_or(0);
    }

    match crate::infrastructure::health_reporter::generate_report(
        &base,
        &project_id,
        &departments,
        &episodes,
        active_alerts.len() as u32,
        total_agents,
    )
    .await
    {
        Ok(report) => (StatusCode::CREATED, Json(json!(report))).into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}

// ---------------------------------------------------------------------------
// D-12: Workload, Deadlocks, Force Timeout
// ---------------------------------------------------------------------------

async fn get_department_workload(
    Path((project_id, dept_id)): Path<(String, String)>,
    State(state): State<AppState>,
) -> impl IntoResponse {
    use crate::adapters::outbound::persistence::episode_store::EpisodeStore;

    let agent_store = AgentStore::new(default_base_dir());
    let agents = agent_store
        .list_agents(&project_id, &dept_id)
        .await
        .unwrap_or_default();

    let ep_store = EpisodeStore::new(default_base_dir());
    let episodes = ep_store
        .list_all_project_episodes(&project_id)
        .await
        .unwrap_or_default();

    let scheduler = &state.project_service;
    let mut entries: Vec<AgentWorkloadEntry> = Vec::new();

    for agent in &agents {
        let is_busy = state
            .project_service
            .scheduler()
            .is_agent_busy(&agent.id)
            .await;
        // Compute success rate from episodes
        let agent_eps: Vec<_> = episodes.iter().filter(|e| e.agent_id == agent.id).collect();
        let success_count = agent_eps.iter().filter(|e| e.outcome.is_success()).count();
        let success_rate = if agent_eps.is_empty() {
            0.0
        } else {
            success_count as f64 / agent_eps.len() as f64
        };
        let queue_depth = if is_busy { 1 } else { 0 };

        entries.push(AgentWorkloadEntry {
            agent_id: agent.id.clone(),
            agent_name: agent.name.clone(),
            is_busy,
            queue_depth,
            success_rate,
        });
    }

    let _ = scheduler;
    (
        StatusCode::OK,
        Json(json!(DepartmentWorkloadResponse { agents: entries })),
    )
        .into_response()
}

async fn detect_deadlocks_handler(Path(project_id): Path<String>) -> impl IntoResponse {
    use crate::adapters::outbound::persistence::department_store::DepartmentStore;
    use crate::application::usecases::task_execution::deadlock_detector;

    let base = default_base_dir();
    let dept_store = DepartmentStore::new(base.clone());
    let task_store = TaskStore::new(base);
    let departments = dept_store
        .list_departments(&project_id)
        .await
        .unwrap_or_default();

    let mut all_tasks = Vec::new();
    for dept in &departments {
        if let Ok(tasks) = task_store.list_tasks(&project_id, &dept.id).await {
            all_tasks.extend(tasks);
        }
    }

    let report = deadlock_detector::detect_deadlocks(&all_tasks);
    (
        StatusCode::OK,
        Json(json!(DeadlockResponse {
            cycles: report.cycles,
            timed_out: report.timed_out,
        })),
    )
        .into_response()
}

async fn force_timeout_task(
    Path((project_id, dept_id, task_id)): Path<(String, String, String)>,
    State(state): State<AppState>,
) -> impl IntoResponse {
    let task_store = TaskStore::new(default_base_dir());
    match task_store.get_task(&project_id, &dept_id, &task_id).await {
        Ok(Some(mut task)) => {
            task.status = TaskStatus::Cancelled;
            task.completed_at = Some(Utc::now());
            if let Err(e) = task_store.save_task(&task).await {
                return (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "error": e.to_string() })),
                )
                    .into_response();
            }
            // Broadcast WS event
            let ws_event = serde_json::json!({
                "type": "task:timeout",
                "projectId": project_id,
                "departmentId": dept_id,
                "taskId": task_id,
            });
            let _ = state.project_service.ws_sender().send(ws_event.to_string());
            (StatusCode::OK, Json(json!({ "status": "cancelled" }))).into_response()
        }
        Ok(None) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Task not found" })),
        )
            .into_response(),
        Err(e) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": e.to_string() })),
        )
            .into_response(),
    }
}
