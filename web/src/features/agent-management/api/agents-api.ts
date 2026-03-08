import type { Agent, CreateAgentInput } from "@/features/agent-management/model/types";
import {
  requestRuntimeJson,
  requireWorkdir,
} from "@/shared/api/runtime-client";

export type AgentLayoutPoint = {
  x: number;
  y: number;
};

export type AgentLayoutSize = {
  width: number;
  height: number;
};

export type AgentLayout = {
  positions: Record<string, AgentLayoutPoint>;
  sizes: Record<string, AgentLayoutSize>;
  zoom?: number;
};

export async function listAgents(workdir?: string): Promise<Agent[]> {
  const normalized = workdir?.trim();
  if (!normalized) {
    return [];
  }

  const encoded = encodeURIComponent(normalized);
  const agents = await requestRuntimeJson<Agent[]>(`/api/runtime/agents?workdir=${encoded}`);
  return [...agents].sort((a, b) => b.createdAt.localeCompare(a.createdAt));
}

export async function createAgent(workdir: string, input: CreateAgentInput): Promise<Agent> {
  const normalized = requireWorkdir(workdir);

  return await requestRuntimeJson<Agent>("/api/runtime/agents", {
    method: "POST",
    body: JSON.stringify({
      workdir: normalized,
      ...input,
    }),
  });
}

export async function updateAgent(
  workdir: string,
  id: string,
  updates: Partial<CreateAgentInput>,
): Promise<Agent> {
  const normalized = requireWorkdir(workdir);

  return await requestRuntimeJson<Agent>(`/api/runtime/agents/${encodeURIComponent(id)}`, {
    method: "PATCH",
    body: JSON.stringify({
      workdir: normalized,
      ...updates,
    }),
  });
}

export async function deleteAgent(workdir: string, id: string): Promise<void> {
  const normalized = requireWorkdir(workdir);
  const encodedWorkdir = encodeURIComponent(normalized);
  await requestRuntimeJson<void>(
    `/api/runtime/agents/${encodeURIComponent(id)}?workdir=${encodedWorkdir}`,
    {
      method: "DELETE",
    },
  );
}

export async function getAgentLayout(workdir: string): Promise<AgentLayout> {
  const normalized = requireWorkdir(workdir);
  const encoded = encodeURIComponent(normalized);

  return await requestRuntimeJson<AgentLayout>(`/api/runtime/agents/layout?workdir=${encoded}`);
}

export async function saveAgentLayout(
  workdir: string,
  layout: AgentLayout,
): Promise<AgentLayout> {
  const normalized = requireWorkdir(workdir);

  return await requestRuntimeJson<AgentLayout>("/api/runtime/agents/layout", {
    method: "POST",
    body: JSON.stringify({
      workdir: normalized,
      positions: layout.positions,
      sizes: layout.sizes,
      zoom: layout.zoom,
    }),
  });
}
