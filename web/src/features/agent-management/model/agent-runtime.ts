import type { AgentType, OrgLevel } from "@/features/agent-management/model/types";

export type AgentProviderAvailability = {
  provider: AgentType;
  binary: string;
  installed: boolean;
  creatable: boolean;
  reason?: string;
};

export type AgentProvidersResponse = {
  providers: AgentProviderAvailability[];
};

export type AgentGuidelineRole = {
  roleName: string;
  orgLevel: OrgLevel;
  sourcePath: string;
};

export type AgentGuidelinesResponse = {
  workdir: string;
  docsRoot: string;
  orgLevels: OrgLevel[];
  roles: AgentGuidelineRole[];
};

export type AgentCommandResponse = {
  ok: boolean;
  requestId: string;
};
