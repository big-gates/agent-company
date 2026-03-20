use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use std::collections::HashMap;

use crate::application::usecases::development_opportunity::OpportunityScanReport;
use crate::domain::project::alert::ProjectAlert;
use crate::domain::project::entities::*;
use crate::domain::project::proposal::{OpportunitySignal, Proposal};
use crate::domain::project::task::{Task, TaskPriority};
use crate::domain::project::workflow_template::WorkflowTemplate;

// ---------------------------------------------------------------------------
// Project DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateProjectRequest {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub settings: Option<ProjectSettings>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateProjectRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub settings: Option<ProjectSettings>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectResponse {
    pub project: Project,
    pub stats: ProjectStats,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProjectStats {
    pub department_count: u32,
    pub agent_count: u32,
    pub active_tasks: u32,
    pub pending_proposals: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectListResponse {
    pub projects: Vec<ProjectSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectSummary {
    pub id: String,
    pub name: String,
    pub department_count: u32,
    pub agent_count: u32,
    pub active_tasks: u32,
    pub pending_proposals: u32,
    pub updated_at: DateTime<Utc>,
}

// ---------------------------------------------------------------------------
// Department DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateDepartmentRequest {
    pub name: String,
    pub category: String,
    pub workdir: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub settings: Option<DepartmentSettings>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateDepartmentRequest {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub settings: Option<DepartmentSettings>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DepartmentResponse {
    pub department: Department,
    pub agent_count: u32,
    pub active_tasks: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DepartmentListResponse {
    pub departments: Vec<DepartmentResponse>,
}

// ---------------------------------------------------------------------------
// Agent DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateAgentRequest {
    pub name: String,
    pub agent_type: String,
    pub role: AgentRoleDto,
    #[serde(default)]
    pub model_override: Option<String>,
    #[serde(default)]
    pub settings: Option<AgentSettings>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentRoleDto {
    pub name: String,
    pub description: String,
    #[serde(default)]
    pub capabilities: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateAgentRequest {
    #[serde(default)]
    pub agent_type: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub role: Option<AgentRoleDto>,
    #[serde(default)]
    pub model_override: Option<String>,
    #[serde(default)]
    pub is_active: Option<bool>,
    #[serde(default)]
    pub settings: Option<AgentSettings>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentResponse {
    pub agent: Agent,
    pub cli_available: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentListResponse {
    pub agents: Vec<AgentResponse>,
}

// ---------------------------------------------------------------------------
// Proposal DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProposalListResponse {
    pub proposals: Vec<Proposal>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApproveProposalRequest {
    #[serde(default)]
    pub comment: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApproveProposalResponse {
    pub proposal_id: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpportunityListResponse {
    pub opportunities: Vec<Proposal>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpportunitySignalListResponse {
    pub signals: Vec<OpportunitySignal>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OpportunityScanResponse {
    pub candidates_detected: usize,
    pub proposals_created: usize,
    pub opportunities: Vec<Proposal>,
    pub signals: Vec<OpportunitySignal>,
    pub scan_status: OpportunityScanStatus,
}

impl From<OpportunityScanReport> for OpportunityScanResponse {
    fn from(report: OpportunityScanReport) -> Self {
        Self {
            candidates_detected: report.candidates_detected,
            proposals_created: report.proposals_created,
            opportunities: report.opportunities,
            signals: report.signals,
            scan_status: report.scan_status,
        }
    }
}

// ---------------------------------------------------------------------------
// Task DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateTaskRequest {
    pub title: String,
    pub description: String,
    pub assigned_agent_id: String,
    #[serde(default)]
    pub priority: Option<TaskPriority>,
    /// Maximum number of automatic retries on failure (0-5).
    #[serde(default)]
    pub max_retries: Option<u32>,
    #[serde(default)]
    pub tags: Option<Vec<String>>,
    #[serde(default)]
    pub category: Option<String>,
    /// Task IDs that must complete before this task starts.
    #[serde(default)]
    pub depends_on: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TaskRespondRequest {
    pub response: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskListResponse {
    pub tasks: Vec<Task>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ProjectTasksQuery {
    pub status: Option<String>,
    pub department_id: Option<String>,
    pub priority: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EnrichedTaskDto {
    #[serde(flatten)]
    pub task: Task,
    pub department_name: String,
    pub agent_name: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProjectTaskListResponse {
    pub tasks: Vec<EnrichedTaskDto>,
}

// ---------------------------------------------------------------------------
// Dashboard DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardProjectInfo {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub settings: ProjectSettings,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DashboardSummaryResponse {
    pub project: DashboardProjectInfo,
    pub departments: Vec<DepartmentOverviewDto>,
    pub pending_proposals: u32,
    pub active_tasks: u32,
    pub completed_tasks_today: u32,
    #[serde(default)]
    pub total_tasks: u32,
    #[serde(default)]
    pub failed_tasks: u32,
    #[serde(default)]
    pub total_agents: u32,
    #[serde(default)]
    pub working_agents: u32,
    /// Overall success rate as a percentage (0-100).
    #[serde(default)]
    pub success_rate: f64,
    /// Per-department analytics.
    #[serde(default)]
    pub department_analytics: Vec<DepartmentAnalytics>,
    #[serde(default)]
    pub opportunity_scan_status: OpportunityScanStatus,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DepartmentAnalytics {
    pub department_id: String,
    pub department_name: String,
    pub total_tasks: u32,
    pub completed: u32,
    pub failed: u32,
    pub success_rate: f64,
    pub avg_duration_sec: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DepartmentOverviewDto {
    pub id: String,
    pub name: String,
    pub category: String,
    pub agents: Vec<AgentOverviewDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentOverviewDto {
    pub id: String,
    pub name: String,
    pub agent_type: String,
    pub status: String,
    pub current_task: Option<String>,
    pub tasks_completed_today: u32,
}

// ---------------------------------------------------------------------------
// Chat DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
pub struct ChatRequest {
    pub message: String,
    pub target_dept_ids: Option<Vec<String>>,
    pub target_agent_ids: Option<Vec<String>>,
    /// Override the orchestrator agent type for this single request.
    #[serde(default)]
    pub orchestrator_type: Option<String>,
    /// Override the orchestrator model for this single request.
    #[serde(default)]
    pub orchestrator_model: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct ChatResponse {
    pub tasks_created: Vec<TaskAssignment>,
    pub summary: String,
    /// Reasoning from the AI orchestrator (if used).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub orchestrator_reasoning: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct UpdateOrchestratorRequest {
    #[serde(default)]
    pub enabled: Option<bool>,
    #[serde(default)]
    pub agent_type: Option<String>,
    #[serde(default)]
    pub model_override: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TaskAssignment {
    pub task_id: String,
    pub department_id: String,
    pub department_name: String,
    pub agent_id: String,
    pub agent_name: String,
    pub title: String,
}

// ---------------------------------------------------------------------------
// Comms DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct CommsMessageDto {
    pub id: String,
    pub message_type: String,
    pub direction: String,
    pub targets: Vec<String>,
    pub impact: String,
    pub title: String,
    pub content: String,
    pub source_department: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CommsListResponse {
    pub messages: Vec<CommsMessageDto>,
}

// ---------------------------------------------------------------------------
// Alert DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
pub struct AlertsQuery {
    #[serde(default)]
    pub include_acknowledged: Option<bool>,
    #[serde(default)]
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AlertListResponse {
    pub alerts: Vec<ProjectAlert>,
}

// ---------------------------------------------------------------------------
// Workflow Template DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
pub struct CreateWorkflowTemplateRequest {
    pub name: String,
    pub description: String,
    pub steps: Vec<TemplateStepDto>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TemplateStepDto {
    pub title_pattern: String,
    pub description_pattern: String,
    pub department_id: String,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub priority: Option<TaskPriority>,
    #[serde(default)]
    pub depends_on_step: Option<usize>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ExecuteWorkflowRequest {
    #[serde(default)]
    pub variables: HashMap<String, String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExecuteWorkflowResponse {
    pub template_id: String,
    pub tasks_created: Vec<TaskAssignment>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WorkflowTemplateListResponse {
    pub templates: Vec<WorkflowTemplate>,
}

// ---------------------------------------------------------------------------
// Health Report DTOs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
pub struct HealthReportsQuery {
    #[serde(default)]
    pub limit: Option<usize>,
}

// ---------------------------------------------------------------------------
// Workload DTOs (D-12)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct AgentWorkloadEntry {
    pub agent_id: String,
    pub agent_name: String,
    pub is_busy: bool,
    pub queue_depth: usize,
    pub success_rate: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct DepartmentWorkloadResponse {
    pub agents: Vec<AgentWorkloadEntry>,
}

// ---------------------------------------------------------------------------
// Deadlock DTOs (D-12)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
pub struct DeadlockResponse {
    pub cycles: Vec<Vec<String>>,
    pub timed_out: Vec<String>,
}
