export type RuntimeEvent = {
  timestamp: string;
  level: string;
  stage: string;
  agent: string;
  workdir: string;
  workId: string;
  operatingMode: RuntimeOperatingMode;
  riskLevel: "low" | "high" | "unknown";
  policyHash: string;
  title?: string;
  message: string;
  source?: string;
};

export type RuntimeSnapshot = {
  workdir: string | null;
  initialized: boolean;
  isRunning: boolean;
  runtimeState: Record<string, unknown> | null;
  liveState: Record<string, unknown> | null;
  events: RuntimeEvent[];
  stdout: string[];
  stderr: string[];
};

export type RuntimeProviderItem = {
  provider: "claude" | "gemini" | "codex";
  binary: string;
  installed: boolean;
  creatable: boolean;
  reason?: string;
};

export type RuntimeProvidersResponse = {
  providers: RuntimeProviderItem[];
};

export type RuntimeAgentGuidelineRole = {
  roleName: string;
  orgLevel: "chief" | "lead" | "member";
  sourcePath: string;
};

export type RuntimeAgentGuidelinesResponse = {
  workdir: string;
  docsRoot: string;
  orgLevels: Array<"chief" | "lead" | "member">;
  roles: RuntimeAgentGuidelineRole[];
};

export type RuntimeApprovalRule = {
  fromStage: string;
  toStage: string;
  transitionKey: string;
  requiredOrgLevels: Array<"chief" | "lead" | "member">;
  requiresUserApproval: boolean;
};

export type RuntimeOperatingMode = "governed" | "silicon-valley";

export type RuntimeOrgChartNode = {
  agentId: string;
  displayName: string;
  agentType: "claude" | "gemini" | "codex";
  orgLevel: "chief" | "lead" | "member";
  roleName: string;
  primaryGoal: string;
  groupId: string;
  teamId?: string | null;
  reportsTo: string | null;
  approvableTransitions: string[];
};

export type RuntimeOrgChartGroup = {
  groupId: string;
  groupName: string;
  rootAgentId: string;
  chiefAgentId?: string | null;
  leadAgentIds: string[];
  memberAgentIds: string[];
  agentIds: string[];
};

export type RuntimeOrgChartResponse = {
  workdir: string;
  generatedAt: string;
  operatingMode: RuntimeOperatingMode;
  orgLevels: Array<"chief" | "lead" | "member">;
  nodes: RuntimeOrgChartNode[];
  groups: RuntimeOrgChartGroup[];
  approvalRules: RuntimeApprovalRule[];
};

export type RuntimeApprovalValidateRequest = {
  workdir: string;
  workId: string;
  fromStage: string;
  toStage: string;
  approverAgentId: string;
  riskLevel?: "low" | "high" | "unknown";
};

export type RuntimeAgentMessageRequest = {
  workdir: string;
  workId: string;
  fromAgent: string;
  toAgent: string;
  channel: "plan" | "work" | "review" | "risk";
  operatingMode: RuntimeOperatingMode;
  riskLevel: "low" | "high" | "unknown";
  summary: string;
  requiredAction: string;
  requiredApprover: string;
  dueBy: string;
};

export type RuntimeAgentMessageResponse = {
  ok: boolean;
  requestId: string;
  message: string;
};

export type RuntimeApprovalValidateResult = {
  ok: boolean;
  allowed: boolean;
  transitionKey: string;
  operatingMode: RuntimeOperatingMode;
  requiredOrgLevels: Array<"chief" | "lead" | "member">;
  requiresUserApproval: boolean;
  approver?: {
    agentId: string;
    displayName: string;
    orgLevel: "chief" | "lead" | "member";
    roleName: string;
  };
  reason: string;
};

export type RuntimeUserApprovalRequest = {
  workdir: string;
  workId: string;
  transitionKey: string;
  approved: boolean;
  note?: string;
};

export type RuntimeUserApprovalAuth = {
  userId: string;
  token: string;
};

export type RuntimeUserApprovalResponse = {
  ok: boolean;
  requestId: string;
  transitionKey: string;
  message: string;
};

export type RuntimeMetricsResponse = {
  workdir: string;
  count: number;
  sourcePath: string;
  events: Array<Record<string, unknown>>;
};

export type RuntimeOperatingModeResponse = {
  workdir: string;
  operatingMode: RuntimeOperatingMode;
  availableModes: RuntimeOperatingMode[];
  initialized: boolean;
  configPath: string;
};

export type RuntimeOperatingModeRequest = {
  workdir: string;
  operatingMode: RuntimeOperatingMode;
};

export type RuntimeSettings = {
  workdir: string | null;
  workdirs: string[];
  settingsPath: string;
};

export type RuntimeSocketMessage =
  | {
      type: "runtime:connected" | "runtime:subscribed";
      payload: { workdir: string | null };
    }
  | {
      type: "runtime:snapshot";
      payload: RuntimeSnapshot;
    }
  | {
      type: "runtime:log";
      payload: {
        workdir: string;
        stream: "stdout" | "stderr";
        line: string;
        timestamp: string;
      };
    }
  | {
      type: "runtime:agent_stream";
      payload: {
        workdir: string;
        agent: string;
        stream: "stdout" | "stderr" | "system";
        content: string;
        requestId: string;
        timestamp: string;
      };
    }
  | {
      type: "runtime:error";
      payload: { message: string };
    };
