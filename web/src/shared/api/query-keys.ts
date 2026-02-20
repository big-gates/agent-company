export const queryKeys = {
  agents: {
    list: () => ["agents", "list"] as const,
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
  },
};
