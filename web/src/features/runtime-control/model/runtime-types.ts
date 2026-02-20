export type RuntimeEvent = {
  timestamp: string;
  level: string;
  stage: string;
  agent: string;
  workId: string;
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

export type RuntimeOrgChartNode = {
  agentId: string;
  displayName: string;
  agentType: "claude" | "gemini" | "codex";
  orgLevel: "chief" | "lead" | "member";
  roleName: string;
  primaryGoal: string;
  reportsTo: string | null;
  approvableTransitions: string[];
};

export type RuntimeOrgChartResponse = {
  workdir: string;
  generatedAt: string;
  orgLevels: Array<"chief" | "lead" | "member">;
  nodes: RuntimeOrgChartNode[];
  approvalRules: RuntimeApprovalRule[];
};

export type RuntimeApprovalValidateRequest = {
  workdir: string;
  fromStage: string;
  toStage: string;
  approverAgentId: string;
};

export type RuntimeApprovalValidateResult = {
  ok: boolean;
  allowed: boolean;
  transitionKey: string;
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
