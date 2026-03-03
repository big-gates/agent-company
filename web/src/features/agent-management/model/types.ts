export type AgentType = "claude" | "gemini" | "codex";
export type OrgLevel = "orchestrator" | "worker";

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
  /** Phase 59: per-agent model override (e.g. "claude-opus-4-5", "gemini-2.0-flash") */
  modelOverride?: string | null;
  /** P4: domain specialization (development, marketing, business, data, content) */
  domain?: string | null;
};

export type CreateAgentInput = Pick<
  Agent,
  "type" | "displayName" | "personaSummary" | "orgLevel" | "roleName" | "primaryGoal"
> & {
  reportsTo?: string | null;
  /** Phase 59: optional model override for this agent */
  modelOverride?: string | null;
  /** P4: domain specialization */
  domain?: string | null;
};
