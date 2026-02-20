import type { Agent, CreateAgentInput } from "@/features/agent-management/model/types";

const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

let agents: Agent[] = [
  {
    id: "agent-1",
    type: "codex",
    displayName: "Codex Builder",
    personaSummary: "구현 중심으로 빠르게 시제품을 만드는 엔지니어",
    roleName: "implementation-engineer",
    primaryGoal: "프론트엔드 기준 아키텍처 구현",
    createdAt: new Date(Date.now() - 1000 * 60 * 30).toISOString(),
  },
  {
    id: "agent-2",
    type: "gemini",
    displayName: "Gemini Analyst",
    personaSummary: "요구사항을 구조화하고 리스크를 선제적으로 분석",
    roleName: "data-analyst",
    primaryGoal: "백로그 우선순위와 KPI 정렬",
    createdAt: new Date(Date.now() - 1000 * 60 * 60).toISOString(),
  },
];

export async function listAgents(): Promise<Agent[]> {
  await wait(120);
  return [...agents].sort((a, b) => b.createdAt.localeCompare(a.createdAt));
}

export async function deleteAgent(id: string): Promise<void> {
  await wait(150);
  agents = agents.filter((agent) => agent.id !== id);
}

export async function updateAgent(id: string, updates: Partial<CreateAgentInput>): Promise<Agent> {
  await wait(180);
  const index = agents.findIndex((a) => a.id === id);
  if (index < 0) throw new Error("Agent not found");
  
  const updatedAgent = { ...agents[index], ...updates };
  agents[index] = updatedAgent;
  return updatedAgent;
}

export async function createAgent(input: CreateAgentInput): Promise<Agent> {
  await wait(180);

  const newAgent: Agent = {
    ...input,
    id: crypto.randomUUID(),
    createdAt: new Date().toISOString(),
  };

  agents = [newAgent, ...agents];
  return newAgent;
}
