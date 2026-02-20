export type AgentType = "claude" | "gemini" | "codex";

export type Agent = {
  id: string;
  type: AgentType;
  displayName: string;
  personaSummary: string;
  roleName: string;
  primaryGoal: string;
  createdAt: string;
};

export type CreateAgentInput = Omit<Agent, "id" | "createdAt">;
