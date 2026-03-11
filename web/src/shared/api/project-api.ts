import { requestRuntimeJson } from "./runtime-client";
import type {
  Agent,
  ApproveProposalRequest,
  CreateAgentRequest,
  CreateDepartmentRequest,
  CreateProjectRequest,
  CreateTaskRequest,
  DashboardSummary,
  Department,
  Proposal,
  Project,
  ProjectListResponse,
  Task,
} from "@/shared/types/project-types";

// --- Projects ---

export async function listProjects() {
  return await requestRuntimeJson<ProjectListResponse>("/api/v1/projects");
}

export async function getProject(projectId: string) {
  const encoded = encodeURIComponent(projectId);
  return await requestRuntimeJson<Project>(`/api/v1/projects/${encoded}`);
}

export async function createProject(data: CreateProjectRequest) {
  return await requestRuntimeJson<Project>("/api/v1/projects", {
    method: "POST",
    body: JSON.stringify(data),
  });
}

export async function updateProject(
  projectId: string,
  data: Partial<Project>,
) {
  const encoded = encodeURIComponent(projectId);
  return await requestRuntimeJson<Project>(`/api/v1/projects/${encoded}`, {
    method: "PATCH",
    body: JSON.stringify(data),
  });
}

export async function deleteProject(projectId: string) {
  const encoded = encodeURIComponent(projectId);
  return await requestRuntimeJson<{ ok: boolean }>(
    `/api/v1/projects/${encoded}`,
    { method: "DELETE" },
  );
}

// --- Departments ---

export async function listDepartments(projectId: string) {
  const encodedProject = encodeURIComponent(projectId);
  return await requestRuntimeJson<Department[]>(
    `/api/v1/projects/${encodedProject}/departments`,
  );
}

export async function getDepartment(projectId: string, deptId: string) {
  const encodedProject = encodeURIComponent(projectId);
  const encodedDept = encodeURIComponent(deptId);
  return await requestRuntimeJson<Department>(
    `/api/v1/projects/${encodedProject}/departments/${encodedDept}`,
  );
}

export async function createDepartment(
  projectId: string,
  data: CreateDepartmentRequest,
) {
  const encodedProject = encodeURIComponent(projectId);
  return await requestRuntimeJson<Department>(
    `/api/v1/projects/${encodedProject}/departments`,
    {
      method: "POST",
      body: JSON.stringify(data),
    },
  );
}

export async function updateDepartment(
  projectId: string,
  deptId: string,
  data: Partial<Department>,
) {
  const encodedProject = encodeURIComponent(projectId);
  const encodedDept = encodeURIComponent(deptId);
  return await requestRuntimeJson<Department>(
    `/api/v1/projects/${encodedProject}/departments/${encodedDept}`,
    {
      method: "PATCH",
      body: JSON.stringify(data),
    },
  );
}

export async function deleteDepartment(projectId: string, deptId: string) {
  const encodedProject = encodeURIComponent(projectId);
  const encodedDept = encodeURIComponent(deptId);
  return await requestRuntimeJson<{ ok: boolean }>(
    `/api/v1/projects/${encodedProject}/departments/${encodedDept}`,
    { method: "DELETE" },
  );
}

// --- Agents ---

export async function listAgents(projectId: string, deptId: string) {
  const encodedProject = encodeURIComponent(projectId);
  const encodedDept = encodeURIComponent(deptId);
  return await requestRuntimeJson<Agent[]>(
    `/api/v1/projects/${encodedProject}/departments/${encodedDept}/agents`,
  );
}

export async function getAgent(
  projectId: string,
  deptId: string,
  agentId: string,
) {
  const encodedProject = encodeURIComponent(projectId);
  const encodedDept = encodeURIComponent(deptId);
  const encodedAgent = encodeURIComponent(agentId);
  return await requestRuntimeJson<Agent>(
    `/api/v1/projects/${encodedProject}/departments/${encodedDept}/agents/${encodedAgent}`,
  );
}

export async function createAgent(
  projectId: string,
  deptId: string,
  data: CreateAgentRequest,
) {
  const encodedProject = encodeURIComponent(projectId);
  const encodedDept = encodeURIComponent(deptId);
  return await requestRuntimeJson<Agent>(
    `/api/v1/projects/${encodedProject}/departments/${encodedDept}/agents`,
    {
      method: "POST",
      body: JSON.stringify(data),
    },
  );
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
  return await requestRuntimeJson<Agent>(
    `/api/v1/projects/${encodedProject}/departments/${encodedDept}/agents/${encodedAgent}`,
    {
      method: "PATCH",
      body: JSON.stringify(data),
    },
  );
}

export async function deleteAgent(
  projectId: string,
  deptId: string,
  agentId: string,
) {
  const encodedProject = encodeURIComponent(projectId);
  const encodedDept = encodeURIComponent(deptId);
  const encodedAgent = encodeURIComponent(agentId);
  return await requestRuntimeJson<{ ok: boolean }>(
    `/api/v1/projects/${encodedProject}/departments/${encodedDept}/agents/${encodedAgent}`,
    { method: "DELETE" },
  );
}

// --- Proposals ---

export async function listProposals(projectId: string) {
  const encodedProject = encodeURIComponent(projectId);
  return await requestRuntimeJson<Proposal[]>(
    `/api/v1/projects/${encodedProject}/proposals`,
  );
}

export async function listPendingProposals(projectId: string) {
  const encodedProject = encodeURIComponent(projectId);
  return await requestRuntimeJson<Proposal[]>(
    `/api/v1/projects/${encodedProject}/proposals?status=pending`,
  );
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

// --- Tasks ---

export async function listTasks(projectId: string, deptId: string) {
  const encodedProject = encodeURIComponent(projectId);
  const encodedDept = encodeURIComponent(deptId);
  return await requestRuntimeJson<Task[]>(
    `/api/v1/projects/${encodedProject}/departments/${encodedDept}/tasks`,
  );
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

// --- Dashboard ---

export async function getDashboardSummary(projectId: string) {
  const encodedProject = encodeURIComponent(projectId);
  return await requestRuntimeJson<DashboardSummary>(
    `/api/v1/projects/${encodedProject}/dashboard/summary`,
  );
}
