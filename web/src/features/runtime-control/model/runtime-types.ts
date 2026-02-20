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
