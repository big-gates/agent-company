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
    operatingMode: (workdir: string) =>
      ["runtime", "operating-mode", workdir] as const,
    metrics: (workdir: string, limit: number) =>
      ["runtime", "metrics", workdir, limit] as const,
    agentGuidelines: (workdir: string) =>
      ["runtime", "agent-guidelines", workdir] as const,
    orgChart: (workdir: string) => ["runtime", "org-chart", workdir] as const,
    scalingPolicy: (workdir: string) =>
      ["runtime", "scaling-policy", workdir] as const,
    scalingStatus: (workdir: string, orchestratorGroupId: string) =>
      ["runtime", "scaling-status", workdir, orchestratorGroupId] as const,
    agents: (workdir: string) => ["runtime", "agents", workdir] as const,
    teamTemplates: () => ["runtime", "team-templates"] as const,
  },
};
