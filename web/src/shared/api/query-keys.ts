export const queryKeys = {
  agents: {
    list: (workdir: string) => ["agents", "list", workdir] as const,
  },
  goals: {
    list: () => ["goals", "list"] as const,
  },
  logs: {
    list: () => ["logs", "list"] as const,
  },
  runtime: {
    status: (workdir: string) => ["runtime", "status", workdir] as const,
    providers: () => ["runtime", "providers"] as const,
    agentGuidelines: (workdir: string) =>
      ["runtime", "agent-guidelines", workdir] as const,
    orgChart: (workdir: string) => ["runtime", "org-chart", workdir] as const,
  },
};
