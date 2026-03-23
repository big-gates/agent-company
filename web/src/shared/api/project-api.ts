import { requestRuntimeJson, requestRuntimeVoid } from "./runtime-client";
import type {
  Agent,
  AgentMemory,
  AgentProfile,
  ApproveProposalRequest,
  CommsMessage,
  CreateAgentRequest,
  CreateDepartmentRequest,
  CreateProjectRequest,
  CreateTaskRequest,
  CreateWorkflowTemplateRequest,
  DashboardSummary,
  Department,
  EnrichedTask,
  Episode,
  HealthReport,
  LearningInsight,
  LearningStats,
  PatrolResult,
  ProjectAlert,
  ProjectDirectionGraph,
  Proposal,
  Project,
  ProjectListResponse,
  ProjectResponse,
  RoutingFeedback,
  SharedContext,
  Task,
  TimelineEvent,
  WorkflowTemplate,
  DepartmentWorkloadResponse,
  DeadlockReport,
  OpportunityScanResponse,
  OpportunitySignal,
} from "@/shared/types/project-types";

// --- Backend wrapper types (not exported — unwrapped before returning) ---

interface DepartmentResponse {
  department: Department;
  agent_count: number;
  active_tasks: number;
}

interface DepartmentListResponse {
  departments: DepartmentResponse[];
}

interface AgentResponse {
  agent: Agent;
  cli_available: boolean;
}

interface AgentListResponse {
  agents: AgentResponse[];
}

interface ProposalListResponse {
  proposals: Proposal[];
}

interface TaskListResponse {
  tasks: Task[];
}

interface ProjectTaskListResponse {
  tasks: EnrichedTask[];
}

// --- Projects ---

export async function listProjects() {
  return await requestRuntimeJson<ProjectListResponse>("/api/v1/projects");
}

export async function getProject(projectId: string) {
  const encoded = encodeURIComponent(projectId);
  const res = await requestRuntimeJson<ProjectResponse>(
    `/api/v1/projects/${encoded}`,
  );
  return res.project;
}

export async function createProject(data: CreateProjectRequest) {
  const res = await requestRuntimeJson<ProjectResponse>("/api/v1/projects", {
    method: "POST",
    body: JSON.stringify(data),
  });
  return res.project;
}

export async function updateProject(
  projectId: string,
  data: Partial<Project>,
) {
  const encoded = encodeURIComponent(projectId);
  const res = await requestRuntimeJson<ProjectResponse>(
    `/api/v1/projects/${encoded}`,
    {
      method: "PUT",
      body: JSON.stringify(data),
    },
  );
  return res.project;
}

export async function deleteProject(projectId: string) {
  const encoded = encodeURIComponent(projectId);
  await requestRuntimeVoid(`/api/v1/projects/${encoded}`, {
    method: "DELETE",
  });
}

// --- Departments ---

export async function listDepartments(projectId: string) {
  const encodedProject = encodeURIComponent(projectId);
  const res = await requestRuntimeJson<DepartmentListResponse>(
    `/api/v1/projects/${encodedProject}/departments`,
  );
  return res.departments.map((d) => d.department);
}

export async function getDepartment(projectId: string, deptId: string) {
  const encodedProject = encodeURIComponent(projectId);
  const encodedDept = encodeURIComponent(deptId);
  const res = await requestRuntimeJson<DepartmentResponse>(
    `/api/v1/projects/${encodedProject}/departments/${encodedDept}`,
  );
  return res.department;
}

export async function createDepartment(
  projectId: string,
  data: CreateDepartmentRequest,
) {
  const encodedProject = encodeURIComponent(projectId);
  const res = await requestRuntimeJson<DepartmentResponse>(
    `/api/v1/projects/${encodedProject}/departments`,
    {
      method: "POST",
      body: JSON.stringify(data),
    },
  );
  return res.department;
}

export async function updateDepartment(
  projectId: string,
  deptId: string,
  data: Partial<Department>,
) {
  const encodedProject = encodeURIComponent(projectId);
  const encodedDept = encodeURIComponent(deptId);
  const res = await requestRuntimeJson<DepartmentResponse>(
    `/api/v1/projects/${encodedProject}/departments/${encodedDept}`,
    {
      method: "PUT",
      body: JSON.stringify(data),
    },
  );
  return res.department;
}

export async function deleteDepartment(projectId: string, deptId: string) {
  const encodedProject = encodeURIComponent(projectId);
  const encodedDept = encodeURIComponent(deptId);
  await requestRuntimeVoid(
    `/api/v1/projects/${encodedProject}/departments/${encodedDept}`,
    { method: "DELETE" },
  );
}

// --- Agents ---

export async function listAgents(projectId: string, deptId: string) {
  const encodedProject = encodeURIComponent(projectId);
  const encodedDept = encodeURIComponent(deptId);
  const res = await requestRuntimeJson<AgentListResponse>(
    `/api/v1/projects/${encodedProject}/departments/${encodedDept}/agents`,
  );
  return res.agents.map((a) => a.agent);
}

export async function getAgent(
  projectId: string,
  deptId: string,
  agentId: string,
) {
  const encodedProject = encodeURIComponent(projectId);
  const encodedDept = encodeURIComponent(deptId);
  const encodedAgent = encodeURIComponent(agentId);
  const res = await requestRuntimeJson<AgentResponse>(
    `/api/v1/projects/${encodedProject}/departments/${encodedDept}/agents/${encodedAgent}`,
  );
  return res.agent;
}

export async function createAgent(
  projectId: string,
  deptId: string,
  data: CreateAgentRequest,
) {
  const encodedProject = encodeURIComponent(projectId);
  const encodedDept = encodeURIComponent(deptId);
  const res = await requestRuntimeJson<AgentResponse>(
    `/api/v1/projects/${encodedProject}/departments/${encodedDept}/agents`,
    {
      method: "POST",
      body: JSON.stringify(data),
    },
  );
  return res.agent;
}

export async function updateAgent(
  projectId: string,
  deptId: string,
  agentId: string,
  data: Partial<Agent>,
) {
  const encodedProject = encodeURIComponent(projectId);
  const encodedDept = encodeURIComponent(deptId);
  const encodedAgent = encodeURIComponent(agentId);
  const res = await requestRuntimeJson<AgentResponse>(
    `/api/v1/projects/${encodedProject}/departments/${encodedDept}/agents/${encodedAgent}`,
    {
      method: "PATCH",
      body: JSON.stringify(data),
    },
  );
  return res.agent;
}

export async function deleteAgent(
  projectId: string,
  deptId: string,
  agentId: string,
) {
  const encodedProject = encodeURIComponent(projectId);
  const encodedDept = encodeURIComponent(deptId);
  const encodedAgent = encodeURIComponent(agentId);
  await requestRuntimeVoid(
    `/api/v1/projects/${encodedProject}/departments/${encodedDept}/agents/${encodedAgent}`,
    { method: "DELETE" },
  );
}

// --- Proposals ---

export async function listProposals(projectId: string) {
  const encodedProject = encodeURIComponent(projectId);
  const res = await requestRuntimeJson<ProposalListResponse>(
    `/api/v1/projects/${encodedProject}/proposals`,
  );
  return res.proposals;
}

export async function listPendingProposals(projectId: string) {
  const encodedProject = encodeURIComponent(projectId);
  const res = await requestRuntimeJson<ProposalListResponse>(
    `/api/v1/projects/${encodedProject}/proposals?status=pending`,
  );
  return res.proposals;
}

export async function approveProposal(
  projectId: string,
  proposalId: string,
  data?: ApproveProposalRequest,
) {
  const encodedProject = encodeURIComponent(projectId);
  const encodedProposal = encodeURIComponent(proposalId);
  return await requestRuntimeJson<Proposal>(
    `/api/v1/projects/${encodedProject}/proposals/${encodedProposal}/approve`,
    {
      method: "POST",
      body: JSON.stringify(data ?? {}),
    },
  );
}

export async function rejectProposal(
  projectId: string,
  proposalId: string,
) {
  const encodedProject = encodeURIComponent(projectId);
  const encodedProposal = encodeURIComponent(proposalId);
  return await requestRuntimeJson<Proposal>(
    `/api/v1/projects/${encodedProject}/proposals/${encodedProposal}/reject`,
    { method: "POST" },
  );
}

// --- Opportunities ---

export async function listOpportunities(projectId: string) {
  const encodedProject = encodeURIComponent(projectId);
  const res = await requestRuntimeJson<{ opportunities: Proposal[] }>(
    `/api/v1/projects/${encodedProject}/opportunities`,
  );
  return res.opportunities;
}

export async function scanOpportunities(
  projectId: string,
): Promise<OpportunityScanResponse> {
  const encodedProject = encodeURIComponent(projectId);
  return await requestRuntimeJson<OpportunityScanResponse>(
    `/api/v1/projects/${encodedProject}/opportunities/scan`,
    { method: "POST" },
  );
}

export async function listOpportunitySignals(
  projectId: string,
): Promise<OpportunitySignal[]> {
  const encodedProject = encodeURIComponent(projectId);
  const res = await requestRuntimeJson<{ signals: OpportunitySignal[] }>(
    `/api/v1/projects/${encodedProject}/opportunities/signals`,
  );
  return res.signals;
}

// --- Tasks ---

export async function listTasks(projectId: string, deptId: string) {
  const encodedProject = encodeURIComponent(projectId);
  const encodedDept = encodeURIComponent(deptId);
  const res = await requestRuntimeJson<TaskListResponse>(
    `/api/v1/projects/${encodedProject}/departments/${encodedDept}/tasks`,
  );
  return res.tasks;
}

export async function createTask(
  projectId: string,
  deptId: string,
  data: CreateTaskRequest,
) {
  const encodedProject = encodeURIComponent(projectId);
  const encodedDept = encodeURIComponent(deptId);
  return await requestRuntimeJson<Task>(
    `/api/v1/projects/${encodedProject}/departments/${encodedDept}/tasks`,
    {
      method: "POST",
      body: JSON.stringify(data),
    },
  );
}

export async function retryTask(
  projectId: string,
  deptId: string,
  taskId: string,
) {
  const encodedProject = encodeURIComponent(projectId);
  const encodedDept = encodeURIComponent(deptId);
  const encodedTask = encodeURIComponent(taskId);
  return await requestRuntimeJson<Task>(
    `/api/v1/projects/${encodedProject}/departments/${encodedDept}/tasks/${encodedTask}/retry`,
    { method: "POST" },
  );
}

export async function cancelTask(
  projectId: string,
  deptId: string,
  taskId: string,
) {
  const encodedProject = encodeURIComponent(projectId);
  const encodedDept = encodeURIComponent(deptId);
  const encodedTask = encodeURIComponent(taskId);
  return await requestRuntimeJson<{ status: string; taskId: string }>(
    `/api/v1/projects/${encodedProject}/departments/${encodedDept}/tasks/${encodedTask}/cancel`,
    { method: "POST" },
  );
}

export async function respondToTask(
  projectId: string,
  deptId: string,
  taskId: string,
  response: string,
): Promise<{ status: string; task: Task }> {
  const encodedProject = encodeURIComponent(projectId);
  const encodedDept = encodeURIComponent(deptId);
  const encodedTask = encodeURIComponent(taskId);
  return await requestRuntimeJson<{ status: string; task: Task }>(
    `/api/v1/projects/${encodedProject}/departments/${encodedDept}/tasks/${encodedTask}/respond`,
    {
      method: "POST",
      body: JSON.stringify({ response }),
    },
  );
}

export async function listProjectTasks(
  projectId: string,
  query?: { status?: string; department_id?: string; priority?: string },
): Promise<EnrichedTask[]> {
  const encodedProject = encodeURIComponent(projectId);
  const params = new URLSearchParams();
  if (query?.status) params.set("status", query.status);
  if (query?.department_id) params.set("department_id", query.department_id);
  if (query?.priority) params.set("priority", query.priority);
  const qs = params.toString();
  const url = `/api/v1/projects/${encodedProject}/tasks${qs ? `?${qs}` : ""}`;
  const res = await requestRuntimeJson<ProjectTaskListResponse>(url);
  return res.tasks;
}

export async function listExecutionHistory(
  projectId: string,
  limit = 20,
): Promise<EnrichedTask[]> {
  const encodedProject = encodeURIComponent(projectId);
  const res = await requestRuntimeJson<ProjectTaskListResponse>(
    `/api/v1/projects/${encodedProject}/execution/history?limit=${String(limit)}`,
  );
  return res.tasks;
}

// --- Dashboard ---

export async function getDashboardSummary(projectId: string) {
  const encodedProject = encodeURIComponent(projectId);
  return await requestRuntimeJson<DashboardSummary>(
    `/api/v1/projects/${encodedProject}/dashboard/summary`,
  );
}

// --- Learning ---

export async function getLearningInsights(projectId: string) {
  const encoded = encodeURIComponent(projectId);
  return await requestRuntimeJson<{ insights: LearningInsight[] }>(
    `/api/v1/projects/${encoded}/learning/insights`,
  );
}

export async function getLearningStats(projectId: string, deptId: string) {
  const encodedProject = encodeURIComponent(projectId);
  const encodedDept = encodeURIComponent(deptId);
  return await requestRuntimeJson<LearningStats>(
    `/api/v1/projects/${encodedProject}/learning/departments/${encodedDept}/stats`,
  );
}

export async function getEpisodes(projectId: string, deptId: string) {
  const encodedProject = encodeURIComponent(projectId);
  const encodedDept = encodeURIComponent(deptId);
  return await requestRuntimeJson<{ episodes: Episode[] }>(
    `/api/v1/projects/${encodedProject}/learning/departments/${encodedDept}/episodes`,
  );
}

export async function getAgentMemory(
  projectId: string,
  deptId: string,
  agentId: string,
) {
  const encodedProject = encodeURIComponent(projectId);
  const encodedDept = encodeURIComponent(deptId);
  const encodedAgent = encodeURIComponent(agentId);
  return await requestRuntimeJson<AgentMemory>(
    `/api/v1/projects/${encodedProject}/learning/departments/${encodedDept}/agents/${encodedAgent}/memory`,
  );
}

export async function submitEpisodeFeedback(
  projectId: string,
  deptId: string,
  episodeId: string,
  patchAccepted: boolean,
  reason?: string,
) {
  const encodedProject = encodeURIComponent(projectId);
  const encodedDept = encodeURIComponent(deptId);
  const encodedEpisode = encodeURIComponent(episodeId);
  return await requestRuntimeJson<{ episode: Episode }>(
    `/api/v1/projects/${encodedProject}/learning/departments/${encodedDept}/episodes/${encodedEpisode}/feedback`,
    {
      method: "PATCH",
      body: JSON.stringify({ patch_accepted: patchAccepted, reason }),
    },
  );
}

// --- SharedContexts ---

export async function listSharedContexts(projectId: string) {
  const encoded = encodeURIComponent(projectId);
  const res = await requestRuntimeJson<{ contexts: SharedContext[] }>(
    `/api/v1/projects/${encoded}/contexts`,
  );
  return res.contexts;
}

// --- Patrol ---

export async function runPatrol(projectId: string, deptId: string) {
  const encodedProject = encodeURIComponent(projectId);
  const encodedDept = encodeURIComponent(deptId);
  return await requestRuntimeJson<PatrolResult>(
    `/api/v1/projects/${encodedProject}/departments/${encodedDept}/patrol`,
    { method: "POST" },
  );
}

export async function listDepartmentComms(
  projectId: string,
  deptId: string,
): Promise<CommsMessage[]> {
  const encodedProject = encodeURIComponent(projectId);
  const encodedDept = encodeURIComponent(deptId);
  const res = await requestRuntimeJson<{ messages: CommsMessage[] }>(
    `/api/v1/projects/${encodedProject}/departments/${encodedDept}/comms`,
  );
  return res.messages;
}

// --- Graph ---

export async function getProjectGraph(projectId: string) {
  const encoded = encodeURIComponent(projectId);
  return await requestRuntimeJson<ProjectDirectionGraph>(
    `/api/v1/projects/${encoded}/graph`,
  );
}

// --- Cost Types ---

export interface CostSummary {
  total_cost: number;
  avg_cost_per_task: number;
  total_tasks: number;
  cost_by_provider: Record<string, number>;
}

export interface ModelCostEntry {
  model_name: string;
  total_cost: number;
  task_count: number;
  success_rate: number;
  avg_latency_ms: number;
}

export interface ModelCostResponse {
  models: ModelCostEntry[];
}

export interface DepartmentDailyCost {
  date: string;
  cost: number;
}

export interface DepartmentCostEntry {
  department_name: string;
  department_id: string;
  total_cost: number;
  daily_costs: DepartmentDailyCost[];
}

export interface DepartmentCostResponse {
  departments: DepartmentCostEntry[];
}

// --- Costs ---

export async function getCostSummary(projectId: string): Promise<CostSummary> {
  const encoded = encodeURIComponent(projectId);
  return await requestRuntimeJson<CostSummary>(
    `/api/v1/projects/${encoded}/costs`,
  );
}

export async function getCostsByDepartment(
  projectId: string,
): Promise<DepartmentCostResponse> {
  const encoded = encodeURIComponent(projectId);
  return await requestRuntimeJson<DepartmentCostResponse>(
    `/api/v1/projects/${encoded}/costs/by-department`,
  );
}

export async function getCostsByModel(
  projectId: string,
): Promise<ModelCostResponse> {
  const encoded = encodeURIComponent(projectId);
  return await requestRuntimeJson<ModelCostResponse>(
    `/api/v1/projects/${encoded}/costs/by-model`,
  );
}

// --- Migration ---

export interface MigrationStatus {
  status: "clean" | "legacy_data_found" | "migrated";
  version?: number;
  migrated_at?: string;
}

export interface MigrationResult {
  status: "migrated" | "already_migrated";
  result?: {
    projects_created: number;
    departments_created: number;
    agents_migrated: number;
    skipped_reason?: string;
  };
}

export async function getMigrationStatus() {
  return await requestRuntimeJson<MigrationStatus>(
    "/api/v1/system/migration/status",
  );
}

export async function runMigration() {
  return await requestRuntimeJson<MigrationResult>(
    "/api/v1/system/migration/run",
    { method: "POST" },
  );
}

// --- Execution ---

export async function startProjectExecution(projectId: string) {
  const encodedProject = encodeURIComponent(projectId);
  return await requestRuntimeJson<{ status: string; projectId: string }>(
    `/api/v1/projects/${encodedProject}/execution/start`,
    { method: "POST" },
  );
}

export async function getExecutionStatus(projectId: string) {
  const encodedProject = encodeURIComponent(projectId);
  return await requestRuntimeJson<{ running: boolean; projectId: string }>(
    `/api/v1/projects/${encodedProject}/execution/status`,
  );
}

// --- Loop Control ---

export async function pauseDepartmentLoop(
  projectId: string,
  deptId: string,
) {
  const encodedProject = encodeURIComponent(projectId);
  const encodedDept = encodeURIComponent(deptId);
  return await requestRuntimeJson<{ status: string }>(
    `/api/v1/projects/${encodedProject}/departments/${encodedDept}/loop/pause`,
    { method: "POST" },
  );
}

export async function resumeDepartmentLoop(
  projectId: string,
  deptId: string,
) {
  const encodedProject = encodeURIComponent(projectId);
  const encodedDept = encodeURIComponent(deptId);
  return await requestRuntimeJson<{ status: string }>(
    `/api/v1/projects/${encodedProject}/departments/${encodedDept}/loop/resume`,
    { method: "POST" },
  );
}

export async function getLoopStatuses(projectId: string) {
  const encodedProject = encodeURIComponent(projectId);
  return await requestRuntimeJson<{
    statuses: Array<{ department_id: string; status: string }>;
  }>(`/api/v1/projects/${encodedProject}/loop-status`);
}

// --- Chat ---

export interface TaskAssignment {
  task_id: string;
  department_id: string;
  department_name: string;
  agent_id: string;
  agent_name: string;
  title: string;
}

export interface ChatResponse {
  tasks_created: TaskAssignment[];
  summary: string;
  orchestrator_reasoning?: string;
}

export async function sendChatMessage(
  projectId: string,
  message: string,
  targetDeptIds?: string[],
  targetAgentIds?: string[],
  orchestratorType?: string,
  orchestratorModel?: string,
) {
  const encodedProject = encodeURIComponent(projectId);
  return await requestRuntimeJson<ChatResponse>(
    `/api/v1/projects/${encodedProject}/chat`,
    {
      method: "POST",
      body: JSON.stringify({
        message,
        target_dept_ids: targetDeptIds ?? null,
        target_agent_ids: targetAgentIds ?? null,
        orchestrator_type: orchestratorType ?? null,
        orchestrator_model: orchestratorModel ?? null,
      }),
    },
  );
}

// --- Webhooks ---

export async function sendWebhookEvent(
  projectId: string,
  source: string,
  eventType: string,
  payload: Record<string, unknown>,
) {
  const encodedProject = encodeURIComponent(projectId);
  return await requestRuntimeJson<{ status: string; task_id?: string }>(
    `/api/v1/projects/${encodedProject}/webhooks/intake`,
    {
      method: "POST",
      body: JSON.stringify({ source, event_type: eventType, payload }),
    },
  );
}

// --- Orchestrator ---

export interface OrchestratorConfigResponse {
  enabled: boolean;
  agent_type: string;
  model_override: string | null;
}

export async function getOrchestratorConfig(projectId: string) {
  const encoded = encodeURIComponent(projectId);
  return await requestRuntimeJson<OrchestratorConfigResponse>(
    `/api/v1/projects/${encoded}/orchestrator`,
  );
}

export async function updateOrchestratorConfig(
  projectId: string,
  data: {
    enabled?: boolean;
    agent_type?: string;
    model_override?: string;
  },
) {
  const encoded = encodeURIComponent(projectId);
  return await requestRuntimeJson<OrchestratorConfigResponse>(
    `/api/v1/projects/${encoded}/orchestrator`,
    {
      method: "PATCH",
      body: JSON.stringify(data),
    },
  );
}

// --- Autonomy Metrics ---

export interface ReadinessFactor {
  value: number;
  target: number;
  met: boolean;
}

export interface AutonomyMetrics {
  total_episodes: number;
  auto_approved: number;
  success_rate: number;
  risk_distribution: { low: number; medium: number; high: number };
  total_tasks: number;
  completed_tasks: number;
  failed_tasks: number;
  auto_approved_proposals?: number;
  auto_approved_success_rate?: number;
  auto_resolved_questions?: number;
  auto_resolved_success_rate?: number;
  autonomy_readiness_score?: number;
  readiness_factors?: {
    task_success_rate: ReadinessFactor;
    auto_approval_accuracy: ReadinessFactor;
    auto_resolve_accuracy: ReadinessFactor;
    low_override_rate: ReadinessFactor;
  };
}

export async function getAutonomyMetrics(
  projectId: string,
): Promise<AutonomyMetrics> {
  const encoded = encodeURIComponent(projectId);
  return await requestRuntimeJson<AutonomyMetrics>(
    `/api/v1/projects/${encoded}/autonomy/metrics`,
  );
}

// --- Autonomy Audit ---

export interface AutonomyDecision {
  id: string;
  project_id: string;
  timestamp: string;
  decision_type: Record<string, unknown>;
  autonomy_level: number;
  outcome: "success" | "failed" | "pending";
}

export interface AutonomyAuditResponse {
  decisions: AutonomyDecision[];
}

export async function getAutonomyAudit(
  projectId: string,
  limit = 50,
): Promise<AutonomyDecision[]> {
  const encoded = encodeURIComponent(projectId);
  const res = await requestRuntimeJson<AutonomyAuditResponse>(
    `/api/v1/projects/${encoded}/autonomy/audit?limit=${String(limit)}`,
  );
  return res.decisions;
}

// --- Integrations (Plugin System) ---

import type {
  Integration,
  IntegrationCatalogEntry,
} from "@/shared/types/project-types";

export interface IntegrationCatalogResponse {
  catalog: IntegrationCatalogEntry[];
}

export interface IntegrationListResponse {
  integrations: Integration[];
}

export async function getIntegrationCatalog(
  projectId: string,
): Promise<IntegrationCatalogResponse> {
  const encoded = encodeURIComponent(projectId);
  return await requestRuntimeJson<IntegrationCatalogResponse>(
    `/api/v1/projects/${encoded}/integrations/catalog`,
  );
}

export async function listIntegrations(
  projectId: string,
): Promise<IntegrationListResponse> {
  const encoded = encodeURIComponent(projectId);
  return await requestRuntimeJson<IntegrationListResponse>(
    `/api/v1/projects/${encoded}/integrations`,
  );
}

export async function getIntegration(
  projectId: string,
  integrationId: string,
): Promise<Integration> {
  const encoded = encodeURIComponent(projectId);
  const intEncoded = encodeURIComponent(integrationId);
  return await requestRuntimeJson<Integration>(
    `/api/v1/projects/${encoded}/integrations/${intEncoded}`,
  );
}

export async function installIntegration(
  projectId: string,
  data: { kind: string; display_name?: string; config?: Record<string, unknown> },
): Promise<Integration> {
  const encoded = encodeURIComponent(projectId);
  return await requestRuntimeJson<Integration>(
    `/api/v1/projects/${encoded}/integrations`,
    {
      method: "POST",
      body: JSON.stringify(data),
    },
  );
}

export async function updateIntegration(
  projectId: string,
  integrationId: string,
  data: { config?: Record<string, unknown>; display_name?: string },
): Promise<Integration> {
  const encoded = encodeURIComponent(projectId);
  const intEncoded = encodeURIComponent(integrationId);
  return await requestRuntimeJson<Integration>(
    `/api/v1/projects/${encoded}/integrations/${intEncoded}`,
    {
      method: "PATCH",
      body: JSON.stringify(data),
    },
  );
}

export async function uninstallIntegration(
  projectId: string,
  integrationId: string,
): Promise<{ status: string }> {
  const encoded = encodeURIComponent(projectId);
  const intEncoded = encodeURIComponent(integrationId);
  return await requestRuntimeJson<{ status: string }>(
    `/api/v1/projects/${encoded}/integrations/${intEncoded}`,
    { method: "DELETE" },
  );
}

export async function activateIntegration(
  projectId: string,
  integrationId: string,
): Promise<Integration> {
  const encoded = encodeURIComponent(projectId);
  const intEncoded = encodeURIComponent(integrationId);
  return await requestRuntimeJson<Integration>(
    `/api/v1/projects/${encoded}/integrations/${intEncoded}/activate`,
    { method: "POST" },
  );
}

export async function pauseIntegration(
  projectId: string,
  integrationId: string,
): Promise<Integration> {
  const encoded = encodeURIComponent(projectId);
  const intEncoded = encodeURIComponent(integrationId);
  return await requestRuntimeJson<Integration>(
    `/api/v1/projects/${encoded}/integrations/${intEncoded}/pause`,
    { method: "POST" },
  );
}

// --- Benchmark Results ---

export interface BenchmarkRunSummary {
  run_id: string;
  summary: Record<string, unknown> | null;
  results?: BenchmarkResultEntry[];
}

export interface BenchmarkResultEntry {
  task_name: string;
  category: string;
  difficulty: "easy" | "medium" | "hard";
  status: "pass" | "fail" | "skipped";
  duration_ms: number;
  model_a?: string;
  model_b?: string;
  score_a?: number;
  score_b?: number;
}

export interface BenchmarkResultsResponse {
  runs: BenchmarkRunSummary[];
}

export async function getBenchmarkResults(
  projectId: string,
): Promise<BenchmarkResultsResponse> {
  const encoded = encodeURIComponent(projectId);
  return await requestRuntimeJson<BenchmarkResultsResponse>(
    `/api/v1/projects/${encoded}/benchmarks/results`,
  );
}

export async function getBenchmarkResultDetail(
  projectId: string,
  runId: string,
) {
  const encoded = encodeURIComponent(projectId);
  const runEncoded = encodeURIComponent(runId);
  return await requestRuntimeJson<Record<string, unknown>>(
    `/api/v1/projects/${encoded}/benchmarks/results/${runEncoded}`,
  );
}

// --- Provider Health ---

export interface ProviderHealthStatus {
  name: string;
  endpoint: string;
  is_healthy: boolean;
  latency_ms: number | null;
  available_models: string[];
  last_checked: string;
  error: string | null;
}

export interface ProviderHealthResponse {
  statuses: ProviderHealthStatus[];
}

export async function getProviderHealth(
  projectId: string,
): Promise<ProviderHealthResponse> {
  const encoded = encodeURIComponent(projectId);
  return await requestRuntimeJson<ProviderHealthResponse>(
    `/api/v1/projects/${encoded}/providers/health`,
  );
}

export async function triggerHealthCheck(
  projectId: string,
): Promise<ProviderHealthResponse> {
  const encoded = encodeURIComponent(projectId);
  return await requestRuntimeJson<ProviderHealthResponse>(
    `/api/v1/projects/${encoded}/providers/health/check`,
    { method: "POST" },
  );
}

// --- Model Routing ---

export interface ModelRoutingRule {
  preferred_model: string;
  fallback_model?: string;
  provider_type?: string;
  provider_config?: {
    endpoint?: string;
    api_key?: string;
  };
  cost_weight?: number;
  max_cost_per_task?: number;
}

export interface ModelRoutingResponse {
  routing: Record<string, ModelRoutingRule>;
}

export async function getModelRouting(
  projectId: string,
): Promise<ModelRoutingResponse> {
  const encoded = encodeURIComponent(projectId);
  return await requestRuntimeJson<ModelRoutingResponse>(
    `/api/v1/projects/${encoded}/model-routing`,
  );
}

export async function upsertModelRouting(
  projectId: string,
  category: string,
  rule: ModelRoutingRule,
): Promise<ModelRoutingResponse> {
  const encoded = encodeURIComponent(projectId);
  const catEncoded = encodeURIComponent(category);
  return await requestRuntimeJson<ModelRoutingResponse>(
    `/api/v1/projects/${encoded}/model-routing/${catEncoded}`,
    {
      method: "PUT",
      body: JSON.stringify(rule),
    },
  );
}

export async function deleteModelRouting(
  projectId: string,
  category: string,
): Promise<ModelRoutingResponse> {
  const encoded = encodeURIComponent(projectId);
  const catEncoded = encodeURIComponent(category);
  return await requestRuntimeJson<ModelRoutingResponse>(
    `/api/v1/projects/${encoded}/model-routing/${catEncoded}`,
    { method: "DELETE" },
  );
}

// --- Shadow Mode Results ---

export interface ShadowResult {
  task_id: string;
  primary_output: string;
  shadow_output: string;
  primary_model: string;
  shadow_model: string;
  primary_duration_ms: number;
  shadow_duration_ms: number;
  quality_score: number;
  timestamp: string;
}

export interface ShadowResultsResponse {
  results: ShadowResult[];
}

export async function getShadowResults(
  projectId: string,
): Promise<ShadowResultsResponse> {
  const encoded = encodeURIComponent(projectId);
  return await requestRuntimeJson<ShadowResultsResponse>(
    `/api/v1/projects/${encoded}/shadow/results`,
  );
}

// --- Shadow Stats ---

export interface ShadowModelStat {
  model: string;
  avg_quality: number;
  avg_latency_ms: number;
  count: number;
}

export interface ShadowStatsResponse {
  total_runs: number;
  avg_quality: number;
  avg_latency_ms: number;
  by_model: ShadowModelStat[];
}

export async function getShadowStats(
  projectId: string,
): Promise<ShadowStatsResponse> {
  const encoded = encodeURIComponent(projectId);
  return await requestRuntimeJson<ShadowStatsResponse>(
    `/api/v1/projects/${encoded}/shadow/stats`,
  );
}

// --- Shadow Recommendations ---

export interface RecommendationEvidence {
  sample_count: number;
  primary_avg_quality: number;
  shadow_avg_quality: number;
  quality_delta: number;
  win_rate: number;
  primary_avg_latency_ms: number;
  shadow_avg_latency_ms: number;
}

export type RecommendationStatus = "Pending" | "Applied" | "Dismissed";

export interface RoutingRecommendation {
  id: string;
  category: string;
  current_primary: string;
  recommended_model: string;
  confidence: number;
  evidence: RecommendationEvidence;
  status: RecommendationStatus;
  created_at: string;
}

export interface ShadowRecommendationsResponse {
  recommendations: RoutingRecommendation[];
}

export async function getShadowRecommendations(
  projectId: string,
): Promise<ShadowRecommendationsResponse> {
  const encoded = encodeURIComponent(projectId);
  return await requestRuntimeJson<ShadowRecommendationsResponse>(
    `/api/v1/projects/${encoded}/shadow/recommendations`,
  );
}

export async function applyShadowRecommendation(
  projectId: string,
  recId: string,
): Promise<{ status: string; recommendation: RoutingRecommendation }> {
  const encoded = encodeURIComponent(projectId);
  const recEncoded = encodeURIComponent(recId);
  return await requestRuntimeJson<{
    status: string;
    recommendation: RoutingRecommendation;
  }>(
    `/api/v1/projects/${encoded}/shadow/recommendations/${recEncoded}/apply`,
    { method: "POST" },
  );
}

export async function dismissShadowRecommendation(
  projectId: string,
  recId: string,
): Promise<{ status: string; recommendation: RoutingRecommendation }> {
  const encoded = encodeURIComponent(projectId);
  const recEncoded = encodeURIComponent(recId);
  return await requestRuntimeJson<{
    status: string;
    recommendation: RoutingRecommendation;
  }>(
    `/api/v1/projects/${encoded}/shadow/recommendations/${recEncoded}/dismiss`,
    { method: "POST" },
  );
}

export async function promoteShadow(
  projectId: string,
  category: string,
): Promise<ModelRoutingResponse> {
  const encoded = encodeURIComponent(projectId);
  const catEncoded = encodeURIComponent(category);
  return await requestRuntimeJson<ModelRoutingResponse>(
    `/api/v1/projects/${encoded}/model-routing/${catEncoded}/promote-shadow`,
    { method: "POST" },
  );
}

// --- A/B Experiments ---

export interface ExperimentMetrics {
  total_tasks: number;
  model_a_tasks: number;
  model_b_tasks: number;
  model_a_avg_quality: number;
  model_b_avg_quality: number;
  model_a_avg_latency_ms: number;
  model_b_avg_latency_ms: number;
  model_a_avg_cost: number;
  model_b_avg_cost: number;
  p_value?: number;
  winner?: string;
}

export type ExperimentStatus = "draft" | "running" | "completed" | "cancelled";

export interface ABExperiment {
  id: string;
  name: string;
  category: string;
  model_a: string;
  model_b: string;
  traffic_split: number;
  status: ExperimentStatus;
  metrics: ExperimentMetrics;
  created_at: string;
  started_at?: string;
  completed_at?: string;
  auto_promote?: boolean;
}

export interface ExperimentListResponse {
  experiments: ABExperiment[];
}

export interface CreateExperimentRequest {
  name: string;
  category: string;
  model_a: string;
  model_b: string;
  traffic_split?: number;
  auto_promote?: boolean;
}

export interface RoutingAnalyticsEntry {
  model: string;
  total_cost: number;
  avg_cost: number;
  avg_latency_ms: number;
  avg_quality: number;
  task_count: number;
}

export interface RoutingAnalyticsResponse {
  analytics: RoutingAnalyticsEntry[];
}

export interface BudgetConfig {
  monthly_limit_usd: number | null;
  per_task_limit_usd: number | null;
  alert_threshold_pct: number;
  enforcement_mode: "soft" | "hard";
}

export interface BudgetStatus {
  monthly_total: number;
  monthly_limit: number | null;
  usage_pct: number;
  exceeded: boolean;
  alert: boolean;
  enforcement_mode: "soft" | "hard";
}

export interface BudgetResponse {
  budget_config: BudgetConfig;
  status: BudgetStatus;
}

export async function listExperiments(
  projectId: string,
): Promise<ExperimentListResponse> {
  const encoded = encodeURIComponent(projectId);
  return await requestRuntimeJson<ExperimentListResponse>(
    `/api/v1/projects/${encoded}/experiments`,
  );
}

export async function createExperiment(
  projectId: string,
  data: CreateExperimentRequest,
): Promise<{ experiment: ABExperiment }> {
  const encoded = encodeURIComponent(projectId);
  return await requestRuntimeJson<{ experiment: ABExperiment }>(
    `/api/v1/projects/${encoded}/experiments`,
    {
      method: "POST",
      body: JSON.stringify(data),
    },
  );
}

export async function getExperiment(
  projectId: string,
  experimentId: string,
): Promise<{ experiment: ABExperiment }> {
  const encoded = encodeURIComponent(projectId);
  const expEncoded = encodeURIComponent(experimentId);
  return await requestRuntimeJson<{ experiment: ABExperiment }>(
    `/api/v1/projects/${encoded}/experiments/${expEncoded}`,
  );
}

export async function startExperiment(
  projectId: string,
  experimentId: string,
): Promise<{ experiment: ABExperiment }> {
  const encoded = encodeURIComponent(projectId);
  const expEncoded = encodeURIComponent(experimentId);
  return await requestRuntimeJson<{ experiment: ABExperiment }>(
    `/api/v1/projects/${encoded}/experiments/${expEncoded}/start`,
    { method: "POST" },
  );
}

export async function stopExperiment(
  projectId: string,
  experimentId: string,
): Promise<{ experiment: ABExperiment }> {
  const encoded = encodeURIComponent(projectId);
  const expEncoded = encodeURIComponent(experimentId);
  return await requestRuntimeJson<{ experiment: ABExperiment }>(
    `/api/v1/projects/${encoded}/experiments/${expEncoded}/stop`,
    { method: "POST" },
  );
}

export async function getRoutingAnalytics(
  projectId: string,
): Promise<RoutingAnalyticsResponse> {
  const encoded = encodeURIComponent(projectId);
  return await requestRuntimeJson<RoutingAnalyticsResponse>(
    `/api/v1/projects/${encoded}/routing/analytics`,
  );
}

export async function getBudget(projectId: string): Promise<BudgetResponse> {
  const encoded = encodeURIComponent(projectId);
  return await requestRuntimeJson<BudgetResponse>(
    `/api/v1/projects/${encoded}/budget`,
  );
}

export async function updateBudget(
  projectId: string,
  config: BudgetConfig,
): Promise<BudgetResponse> {
  const encoded = encodeURIComponent(projectId);
  return await requestRuntimeJson<BudgetResponse>(
    `/api/v1/projects/${encoded}/budget`,
    {
      method: "PUT",
      body: JSON.stringify(config),
    },
  );
}

export async function getDepartmentBudget(
  projectId: string,
  deptId: string,
): Promise<BudgetResponse> {
  const encodedProject = encodeURIComponent(projectId);
  const encodedDept = encodeURIComponent(deptId);
  return await requestRuntimeJson<BudgetResponse>(
    `/api/v1/projects/${encodedProject}/departments/${encodedDept}/budget`,
  );
}

export async function toggleExperimentAutoPromote(
  projectId: string,
  experimentId: string,
): Promise<{ experiment: ABExperiment }> {
  const encoded = encodeURIComponent(projectId);
  const expEncoded = encodeURIComponent(experimentId);
  return await requestRuntimeJson<{ experiment: ABExperiment }>(
    `/api/v1/projects/${encoded}/experiments/${expEncoded}/auto-promote`,
    { method: "POST" },
  );
}

// --- Routing Timeseries ---

export interface TimeSeriesPoint {
  date: string;
  model_id: string;
  avg_cost: number;
  avg_quality: number;
  avg_latency_ms: number;
  task_count: number;
}

export interface TimeSeriesResponse {
  series: TimeSeriesPoint[];
}

export async function getRoutingTimeSeries(
  projectId: string,
  days = 30,
): Promise<TimeSeriesResponse> {
  const encoded = encodeURIComponent(projectId);
  return await requestRuntimeJson<TimeSeriesResponse>(
    `/api/v1/projects/${encoded}/routing/analytics/timeseries?days=${days}`,
  );
}

// --- Applied Recommendations (Rollback) ---

export interface AppliedRecommendationRecord {
  recommendation_id: string;
  category: string;
  previous_model: string;
  new_model: string;
  applied_at: string;
  reverted_at: string | null;
  quality_before: number;
}

export interface AppliedRecommendationsResponse {
  records: AppliedRecommendationRecord[];
}

export async function getAppliedRecommendations(
  projectId: string,
): Promise<AppliedRecommendationsResponse> {
  const encoded = encodeURIComponent(projectId);
  return await requestRuntimeJson<AppliedRecommendationsResponse>(
    `/api/v1/projects/${encoded}/shadow/recommendations/applied`,
  );
}

export async function rollbackRecommendation(
  projectId: string,
  recId: string,
): Promise<{ status: string }> {
  const encoded = encodeURIComponent(projectId);
  const recEncoded = encodeURIComponent(recId);
  return await requestRuntimeJson<{ status: string }>(
    `/api/v1/projects/${encoded}/shadow/recommendations/${recEncoded}/rollback`,
    { method: "POST" },
  );
}

// --- Routing Decisions (audit log) ---

export interface RoutingDecision {
  task_id: string;
  department_id: string;
  timestamp: string;
  difficulty_level: string;
  selected_model: string;
  selection_reason: {
    type: string;
    score?: number;
    cost_weight?: number;
    experiment_id?: string;
    variant?: string;
    category?: string;
  };
  candidates: { model_id: string; score: number; rejected: boolean }[];
}

export interface RoutingDecisionsResponse {
  decisions: RoutingDecision[];
}

export async function getRoutingDecisions(
  projectId: string,
  limit = 50,
): Promise<RoutingDecisionsResponse> {
  const encoded = encodeURIComponent(projectId);
  return await requestRuntimeJson<RoutingDecisionsResponse>(
    `/api/v1/projects/${encoded}/routing/decisions?limit=${limit}`,
  );
}

// --- Cost Estimation ---

export interface CostEstimate {
  estimated_cost_usd: number;
  model_id: string;
  estimated_tokens_in: number;
  estimated_tokens_out: number;
  would_exceed_per_task: boolean;
  would_exceed_monthly: boolean;
}

export interface CostEstimateResponse {
  estimate: CostEstimate;
}

export async function estimateTaskCost(
  projectId: string,
  model: string,
  description: string,
): Promise<CostEstimateResponse> {
  const encoded = encodeURIComponent(projectId);
  const params = new URLSearchParams({ model, description });
  return await requestRuntimeJson<CostEstimateResponse>(
    `/api/v1/projects/${encoded}/costs/estimate?${params.toString()}`,
  );
}

// --- Operations Summary ---

export interface OperationsSummary {
  budget_usage_pct: number;
  avg_quality_7d: number;
  avg_cost_7d: number;
  active_experiments: number;
  pending_recommendations: number;
  optimizer_enabled: boolean;
  shadow_enabled: boolean;
  alerts: { severity: string; message: string }[];
}

export async function getOperationsSummary(
  projectId: string,
): Promise<OperationsSummary> {
  const encoded = encodeURIComponent(projectId);
  return await requestRuntimeJson<OperationsSummary>(
    `/api/v1/projects/${encoded}/operations/summary`,
  );
}

// --- Department Model Routing ---

export interface DeptModelRoutingResponse {
  routing: Record<string, ModelRoutingRule>;
}

export async function getDeptModelRouting(
  projectId: string,
  deptId: string,
): Promise<DeptModelRoutingResponse> {
  const encodedProject = encodeURIComponent(projectId);
  const encodedDept = encodeURIComponent(deptId);
  return await requestRuntimeJson<DeptModelRoutingResponse>(
    `/api/v1/projects/${encodedProject}/departments/${encodedDept}/model-routing`,
  );
}

export async function upsertDeptModelRouting(
  projectId: string,
  deptId: string,
  category: string,
  rule: ModelRoutingRule,
): Promise<{ status: string }> {
  const encodedProject = encodeURIComponent(projectId);
  const encodedDept = encodeURIComponent(deptId);
  const encodedCat = encodeURIComponent(category);
  return await requestRuntimeJson<{ status: string }>(
    `/api/v1/projects/${encodedProject}/departments/${encodedDept}/model-routing/${encodedCat}`,
    { method: "PUT", body: JSON.stringify(rule) },
  );
}

export async function deleteDeptModelRouting(
  projectId: string,
  deptId: string,
  category: string,
): Promise<{ status: string }> {
  const encodedProject = encodeURIComponent(projectId);
  const encodedDept = encodeURIComponent(deptId);
  const encodedCat = encodeURIComponent(category);
  return await requestRuntimeJson<{ status: string }>(
    `/api/v1/projects/${encodedProject}/departments/${encodedDept}/model-routing/${encodedCat}`,
    { method: "DELETE" },
  );
}

// --- Filesystem Browse ---

export interface DirectoryEntry {
  name: string;
  path: string;
  is_dir: boolean;
}

export interface BrowseDirectoriesResponse {
  entries: DirectoryEntry[];
  parent: string;
}

export async function browseDirectories(path: string) {
  const encoded = encodeURIComponent(path);
  return await requestRuntimeJson<BrowseDirectoriesResponse>(
    `/api/v1/system/browse-directories?path=${encoded}`,
  );
}

// --- Task Timeline ---

export async function getTaskTimeline(
  projectId: string,
  deptId: string,
  taskId: string,
) {
  const p = encodeURIComponent(projectId);
  const d = encodeURIComponent(deptId);
  const t = encodeURIComponent(taskId);
  return await requestRuntimeJson<TimelineEvent[]>(
    `/api/v1/projects/${p}/departments/${d}/tasks/${t}/timeline`,
  );
}

// --- Agent Profile ---

export async function getAgentProfile(
  projectId: string,
  deptId: string,
  agentId: string,
) {
  const p = encodeURIComponent(projectId);
  const d = encodeURIComponent(deptId);
  const a = encodeURIComponent(agentId);
  return await requestRuntimeJson<AgentProfile>(
    `/api/v1/projects/${p}/learning/departments/${d}/agents/${a}/profile`,
  );
}

// --- Routing Feedback ---

export async function getRoutingFeedback(projectId: string) {
  const p = encodeURIComponent(projectId);
  return await requestRuntimeJson<RoutingFeedback>(
    `/api/v1/projects/${p}/learning/routing-feedback`,
  );
}

// --- Self-Evolution Analysis (E-5) ---

export async function getEvolutionAnalysis(projectId: string) {
  const p = encodeURIComponent(projectId);
  return await requestRuntimeJson<{
    project_id: string;
    analyzed_at: string;
    total_episodes: number;
    weak_spots: {
      category: string;
      model: string;
      success_rate: number;
      failure_count: number;
      common_errors: string[];
    }[];
    strong_spots: {
      category: string;
      model: string;
      success_rate: number;
      task_count: number;
    }[];
    recommendations: {
      recommendation_type: "model_switch" | "prompt_improvement" | "escalation_needed";
      category: string;
      description: string;
      confidence: number;
    }[];
  }>(`/api/v1/projects/${p}/learning/evolution/analysis`);
}

// --- Alerts ---

export async function listAlerts(
  projectId: string,
  includeAcknowledged = false,
  limit = 50,
) {
  const p = encodeURIComponent(projectId);
  return await requestRuntimeJson<{ alerts: ProjectAlert[] }>(
    `/api/v1/projects/${p}/alerts?include_acknowledged=${includeAcknowledged}&limit=${limit}`,
  );
}

export async function acknowledgeAlert(
  projectId: string,
  alertId: string,
) {
  const p = encodeURIComponent(projectId);
  const a = encodeURIComponent(alertId);
  return await requestRuntimeJson<{ status: string }>(
    `/api/v1/projects/${p}/alerts/${a}/acknowledge`,
    { method: "POST" },
  );
}

export async function runAnomalyDetection(projectId: string) {
  const p = encodeURIComponent(projectId);
  return await requestRuntimeJson<{
    detected: number;
    recorded: number;
    alerts: ProjectAlert[];
  }>(`/api/v1/projects/${p}/alerts/detect`, { method: "POST" });
}

// --- Workflow Templates ---

export async function listWorkflowTemplates(projectId: string) {
  const p = encodeURIComponent(projectId);
  return await requestRuntimeJson<{ templates: WorkflowTemplate[] }>(
    `/api/v1/projects/${p}/workflow-templates`,
  );
}

export async function getWorkflowTemplate(
  projectId: string,
  templateId: string,
) {
  const p = encodeURIComponent(projectId);
  const t = encodeURIComponent(templateId);
  return await requestRuntimeJson<WorkflowTemplate>(
    `/api/v1/projects/${p}/workflow-templates/${t}`,
  );
}

export async function createWorkflowTemplate(
  projectId: string,
  body: CreateWorkflowTemplateRequest,
) {
  const p = encodeURIComponent(projectId);
  return await requestRuntimeJson<WorkflowTemplate>(
    `/api/v1/projects/${p}/workflow-templates`,
    { method: "POST", body: JSON.stringify(body) },
  );
}

export async function deleteWorkflowTemplate(
  projectId: string,
  templateId: string,
) {
  const p = encodeURIComponent(projectId);
  const t = encodeURIComponent(templateId);
  return await requestRuntimeJson<{ status: string }>(
    `/api/v1/projects/${p}/workflow-templates/${t}`,
    { method: "DELETE" },
  );
}

export async function executeWorkflowTemplate(
  projectId: string,
  templateId: string,
  variables: Record<string, string>,
) {
  const p = encodeURIComponent(projectId);
  const t = encodeURIComponent(templateId);
  return await requestRuntimeJson<{
    template_id: string;
    tasks_created: TaskAssignment[];
  }>(`/api/v1/projects/${p}/workflow-templates/${t}/execute`, {
    method: "POST",
    body: JSON.stringify({ variables }),
  });
}

// --- Health Reports ---

export async function listHealthReports(
  projectId: string,
  limit = 20,
) {
  const p = encodeURIComponent(projectId);
  return await requestRuntimeJson<{ reports: HealthReport[] }>(
    `/api/v1/projects/${p}/health-reports?limit=${limit}`,
  );
}

export async function generateHealthReport(projectId: string) {
  const p = encodeURIComponent(projectId);
  return await requestRuntimeJson<HealthReport>(
    `/api/v1/projects/${p}/health-reports`,
    { method: "POST" },
  );
}

// --- D-12: Workload, Deadlocks, Force Timeout ---

export async function getDepartmentWorkload(
  projectId: string,
  deptId: string,
): Promise<DepartmentWorkloadResponse> {
  const p = encodeURIComponent(projectId);
  const d = encodeURIComponent(deptId);
  return await requestRuntimeJson<DepartmentWorkloadResponse>(
    `/api/v1/projects/${p}/departments/${d}/workload`,
  );
}

export async function detectDeadlocks(
  projectId: string,
): Promise<DeadlockReport> {
  const p = encodeURIComponent(projectId);
  return await requestRuntimeJson<DeadlockReport>(
    `/api/v1/projects/${p}/deadlocks`,
  );
}

export async function forceTimeoutTask(
  projectId: string,
  deptId: string,
  taskId: string,
): Promise<{ status: string }> {
  const p = encodeURIComponent(projectId);
  const d = encodeURIComponent(deptId);
  const t = encodeURIComponent(taskId);
  return await requestRuntimeJson<{ status: string }>(
    `/api/v1/projects/${p}/departments/${d}/tasks/${t}/timeout`,
    { method: "POST" },
  );
}

// --- Suggestions ---

export async function listSuggestions(
  projectId: string,
): Promise<import("@/shared/types/project-types").Suggestion[]> {
  const p = encodeURIComponent(projectId);
  const res = await requestRuntimeJson<{
    suggestions: import("@/shared/types/project-types").Suggestion[];
  }>(`/api/v1/projects/${p}/suggestions`);
  return res.suggestions;
}

export async function acceptSuggestion(
  projectId: string,
  suggestionId: string,
): Promise<{ suggestion_id: string; status: string; execution_result?: string; executed_at?: string }> {
  const p = encodeURIComponent(projectId);
  const s = encodeURIComponent(suggestionId);
  return requestRuntimeJson<{ suggestion_id: string; status: string; execution_result?: string; executed_at?: string }>(
    `/api/v1/projects/${p}/suggestions/${s}/accept`,
    { method: "POST" },
  );
}

export async function dismissSuggestion(
  projectId: string,
  suggestionId: string,
  reason?: string,
): Promise<void> {
  const p = encodeURIComponent(projectId);
  const s = encodeURIComponent(suggestionId);
  const opts: RequestInit = { method: "POST" };
  if (reason) {
    opts.headers = { "Content-Type": "application/json" };
    opts.body = JSON.stringify({ reason });
  }
  await requestRuntimeVoid(
    `/api/v1/projects/${p}/suggestions/${s}/dismiss`,
    opts,
  );
}

export async function listSuggestionHistory(
  projectId: string,
): Promise<import("@/shared/types/project-types").Suggestion[]> {
  const p = encodeURIComponent(projectId);
  const res = await requestRuntimeJson<{
    suggestions: import("@/shared/types/project-types").Suggestion[];
  }>(`/api/v1/projects/${p}/suggestions/history`);
  return res.suggestions;
}

export async function fetchSuggestionStats(
  projectId: string,
): Promise<import("@/shared/types/project-types").SuggestionStats> {
  const p = encodeURIComponent(projectId);
  return requestRuntimeJson<import("@/shared/types/project-types").SuggestionStats>(
    `/api/v1/projects/${p}/suggestions/stats`,
  );
}

export async function fetchSuggestionImpacts(
  projectId: string,
): Promise<import("@/shared/types/project-types").SuggestionImpact[]> {
  const p = encodeURIComponent(projectId);
  const res = await requestRuntimeJson<{
    impacts: import("@/shared/types/project-types").SuggestionImpact[];
  }>(`/api/v1/projects/${p}/suggestions/impacts`);
  return res.impacts;
}
