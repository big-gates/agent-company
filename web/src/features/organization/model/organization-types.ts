export type OrganizationApprovalOrgLevel = "orchestrator" | "worker";
export type OrganizationRiskLevel = "low" | "high" | "unknown";

export type OrganizationApprovalRule = {
  fromStage: string;
  toStage: string;
  transitionKey: string;
  requiredOrgLevels: OrganizationApprovalOrgLevel[];
  requiresUserApproval: boolean;
};

export type OrganizationNode = {
  agentId: string;
  displayName: string;
  agentType: "claude" | "gemini" | "codex";
  orgLevel: OrganizationApprovalOrgLevel;
  roleName: string;
  primaryGoal: string;
  groupId: string;
  teamId?: string | null;
  reportsTo: string | null;
  approvableTransitions: string[];
};

export type OrganizationChartResponse = {
  workdir: string;
  generatedAt: string;
  operatingMode: "adaptive";
  orgLevels: OrganizationApprovalOrgLevel[];
  nodes: OrganizationNode[];
  groups: Array<{
    groupId: string;
    groupName: string;
    rootAgentId: string;
    chiefAgentId?: string | null;
    workerAgentIds: string[];
    agentIds: string[];
  }>;
  approvalRules: OrganizationApprovalRule[];
};

export type OrganizationApprovalValidateRequest = {
  workdir: string;
  workId: string;
  fromStage: string;
  toStage: string;
  approverAgentId: string;
  riskLevel?: OrganizationRiskLevel;
};

export type OrganizationApprovalValidateResult = {
  ok: boolean;
  allowed: boolean;
  transitionKey: string;
  operatingMode: "adaptive";
  requiredOrgLevels: OrganizationApprovalOrgLevel[];
  requiresUserApproval: boolean;
  approver?: {
    agentId: string;
    displayName: string;
    orgLevel: OrganizationApprovalOrgLevel;
    roleName: string;
  };
  reason: string;
};

export type OrganizationAgentUpdate = {
  reportsTo: string | null;
};
