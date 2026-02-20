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
  groupId: string;
  teamId?: string | null;
  createdAt: string;
};

export type CreateAgentInput = Pick<
  Agent,
  "type" | "displayName" | "personaSummary" | "orgLevel" | "roleName" | "primaryGoal"
> & {
  reportsTo?: string | null;
};
