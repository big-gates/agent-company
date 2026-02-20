export type AgentType = "claude" | "gemini" | "codex";
export type OrgLevel = "chief" | "lead" | "member";

export type Agent = {
  id: string;
  type: AgentType;
  displayName: string;
  personaSummary: string;
  orgLevel: OrgLevel;
  roleName: string;
  primaryGoal: string;
  reportsTo?: string | null;
  createdAt: string;
};

export type CreateAgentInput = Omit<Agent, "id" | "createdAt">;
