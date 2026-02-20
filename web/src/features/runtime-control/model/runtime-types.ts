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
      type: "runtime:error";
      payload: { message: string };
    };
