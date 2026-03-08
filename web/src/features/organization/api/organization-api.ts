import type {
  OrganizationAgentUpdate,
  OrganizationApprovalValidateRequest,
  OrganizationApprovalValidateResult,
  OrganizationChartResponse,
} from "@/features/organization/model/organization-types";
import {
  requestRuntimeJson,
  requireWorkdir,
} from "@/shared/api/runtime-client";

export async function getOrganizationChart(workdir: string) {
  const normalized = requireWorkdir(workdir);
  const encoded = encodeURIComponent(normalized);
  return await requestRuntimeJson<OrganizationChartResponse>(
    `/api/runtime/org-chart?workdir=${encoded}`,
  );
}

export async function validateOrganizationApproval(
  request: OrganizationApprovalValidateRequest,
) {
  return await requestRuntimeJson<OrganizationApprovalValidateResult>(
    "/api/runtime/approval/validate",
    {
      method: "POST",
      body: JSON.stringify(request),
    },
  );
}

export async function updateOrganizationAgent(
  workdir: string,
  agentId: string,
  updates: OrganizationAgentUpdate,
) {
  const normalized = requireWorkdir(workdir);
  return await requestRuntimeJson<{ id: string; reportsTo?: string | null }>(
    `/api/runtime/agents/${encodeURIComponent(agentId)}`,
    {
      method: "PATCH",
      body: JSON.stringify({
        workdir: normalized,
        ...updates,
      }),
    },
  );
}
