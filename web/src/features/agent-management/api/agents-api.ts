import type { Agent, CreateAgentInput } from "@/features/agent-management/model/types";

const DEFAULT_BASE_URL = "http://127.0.0.1:4070";
const RUNTIME_API_BASE_URL =
  import.meta.env.VITE_RUNTIME_API_BASE_URL ?? DEFAULT_BASE_URL;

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

function normalizeRequiredWorkdir(workdir: string) {
  const normalized = workdir.trim();
  if (!normalized) {
    throw new Error("워킹 디렉토리를 먼저 선택해 주세요.");
  }

  return normalized;
}

async function requestAgents<T>(path: string, init?: RequestInit): Promise<T> {
  const response = await fetch(`${RUNTIME_API_BASE_URL}${path}`, {
    headers: {
      "Content-Type": "application/json",
      ...init?.headers,
    },
    ...init,
  });

  if (response.status === 204) {
    return undefined as T;
  }

  const payload = (await response.json().catch(() => null)) as
    | T
    | { errorCode?: string; error?: string; message?: string }
    | null;

  if (!response.ok) {
    const message =
      typeof payload === "object" &&
      payload !== null &&
      (("error" in payload && payload.error) ||
        ("message" in payload && payload.message))
        ? ("error" in payload ? payload.error : payload.message)
        : "에이전트 API 호출에 실패했습니다.";

    throw new Error(message);
  }

  return payload as T;
}

export async function listAgents(workdir?: string): Promise<Agent[]> {
  const normalized = workdir?.trim();
  if (!normalized) {
    return [];
  }

  const encoded = encodeURIComponent(normalized);
  const agents = await requestAgents<Agent[]>(`/api/runtime/agents?workdir=${encoded}`);
  return [...agents].sort((a, b) => b.createdAt.localeCompare(a.createdAt));
}

export async function createAgent(workdir: string, input: CreateAgentInput): Promise<Agent> {
  const normalized = normalizeRequiredWorkdir(workdir);

  return await requestAgents<Agent>("/api/runtime/agents", {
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
  const normalized = normalizeRequiredWorkdir(workdir);

  return await requestAgents<Agent>(`/api/runtime/agents/${encodeURIComponent(id)}`, {
    method: "PATCH",
    body: JSON.stringify({
      workdir: normalized,
      ...updates,
    }),
  });
}

export async function deleteAgent(workdir: string, id: string): Promise<void> {
  const normalized = normalizeRequiredWorkdir(workdir);
  const encodedWorkdir = encodeURIComponent(normalized);
  await requestAgents<void>(
    `/api/runtime/agents/${encodeURIComponent(id)}?workdir=${encodedWorkdir}`,
    {
      method: "DELETE",
    },
  );
}

export async function getAgentLayout(workdir: string): Promise<AgentLayout> {
  const normalized = normalizeRequiredWorkdir(workdir);
  const encoded = encodeURIComponent(normalized);

  return await requestAgents<AgentLayout>(`/api/runtime/agents/layout?workdir=${encoded}`);
}

export async function saveAgentLayout(
  workdir: string,
  layout: AgentLayout,
): Promise<AgentLayout> {
  const normalized = normalizeRequiredWorkdir(workdir);

  return await requestAgents<AgentLayout>("/api/runtime/agents/layout", {
    method: "POST",
    body: JSON.stringify({
      workdir: normalized,
      positions: layout.positions,
      sizes: layout.sizes,
      zoom: layout.zoom,
    }),
  });
}
