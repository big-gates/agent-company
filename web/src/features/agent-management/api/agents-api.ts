import type { Agent, CreateAgentInput } from "@/features/agent-management/model/types";

const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

let agents: Agent[] = [];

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
