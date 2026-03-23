export const projectQueryKeys = {
  projects: {
    all: ["projects"] as const,
    detail: (id: string) => ["projects", id] as const,
  },
  departments: {
    all: (projectId: string) =>
      ["projects", projectId, "departments"] as const,
    detail: (projectId: string, deptId: string) =>
      ["projects", projectId, "departments", deptId] as const,
  },
  agents: {
    all: (projectId: string, deptId: string) =>
      ["projects", projectId, "departments", deptId, "agents"] as const,
    detail: (projectId: string, deptId: string, agentId: string) =>
      [
        "projects",
        projectId,
        "departments",
        deptId,
        "agents",
        agentId,
      ] as const,
  },
  proposals: {
    all: (projectId: string) =>
      ["projects", projectId, "proposals"] as const,
    pending: (projectId: string) =>
      ["projects", projectId, "proposals", "pending"] as const,
  },
  opportunities: {
    all: (projectId: string) =>
      ["projects", projectId, "opportunities"] as const,
    signals: (projectId: string) =>
      ["projects", projectId, "opportunities", "signals"] as const,
  },
  tasks: {
    all: (projectId: string, deptId: string) =>
      ["projects", projectId, "departments", deptId, "tasks"] as const,
  },
  dashboard: {
    summary: (projectId: string) =>
      ["projects", projectId, "dashboard", "summary"] as const,
  },
  graph: {
    detail: (projectId: string) =>
      ["projects", projectId, "graph"] as const,
  },
  contexts: {
    all: (projectId: string) =>
      ["projects", projectId, "contexts"] as const,
  },
  learning: {
    insights: (projectId: string) =>
      ["projects", projectId, "learning", "insights"] as const,
    stats: (projectId: string, deptId: string) =>
      ["projects", projectId, "learning", deptId, "stats"] as const,
    episodes: (projectId: string, deptId: string) =>
      ["projects", projectId, "learning", deptId, "episodes"] as const,
    memory: (projectId: string, deptId: string, agentId: string) =>
      ["projects", projectId, "learning", deptId, agentId, "memory"] as const,
  },
  kanban: {
    tasks: (projectId: string) =>
      ["projects", projectId, "kanban", "tasks"] as const,
  },
  loop: {
    statuses: (projectId: string) =>
      ["projects", projectId, "loop", "statuses"] as const,
  },
  comms: {
    all: (projectId: string, deptId: string) =>
      ["projects", projectId, "departments", deptId, "comms"] as const,
  },
  autonomy: {
    metrics: (projectId: string) =>
      ["projects", projectId, "autonomy", "metrics"] as const,
    audit: (projectId: string) =>
      ["projects", projectId, "autonomy", "audit"] as const,
  },
  execution: {
    history: (projectId: string) =>
      ["projects", projectId, "execution", "history"] as const,
  },
  costs: {
    summary: (projectId: string) =>
      ["projects", projectId, "costs", "summary"] as const,
    byDepartment: (projectId: string) =>
      ["projects", projectId, "costs", "by-department"] as const,
    byModel: (projectId: string) =>
      ["projects", projectId, "costs", "by-model"] as const,
  },
  integrations: {
    catalog: (projectId: string) =>
      ["projects", projectId, "integrations", "catalog"] as const,
    all: (projectId: string) =>
      ["projects", projectId, "integrations"] as const,
    detail: (projectId: string, integrationId: string) =>
      ["projects", projectId, "integrations", integrationId] as const,
  },
  benchmarks: {
    results: (projectId: string) =>
      ["projects", projectId, "benchmarks", "results"] as const,
    detail: (projectId: string, runId: string) =>
      ["projects", projectId, "benchmarks", "results", runId] as const,
  },
  shadow: {
    results: (projectId: string) =>
      ["projects", projectId, "shadow", "results"] as const,
    stats: (projectId: string) =>
      ["projects", projectId, "shadow", "stats"] as const,
    recommendations: (projectId: string) =>
      ["projects", projectId, "shadow", "recommendations"] as const,
  },
  modelRouting: {
    all: (projectId: string) =>
      ["projects", projectId, "model-routing"] as const,
  },
  providerHealth: {
    all: (projectId: string) =>
      ["projects", projectId, "providers", "health"] as const,
  },
  experiments: {
    all: (projectId: string) =>
      ["projects", projectId, "experiments"] as const,
    detail: (projectId: string, experimentId: string) =>
      ["projects", projectId, "experiments", experimentId] as const,
  },
  routingAnalytics: {
    all: (projectId: string) =>
      ["projects", projectId, "routing", "analytics"] as const,
    timeseries: (projectId: string) =>
      ["projects", projectId, "routing", "analytics", "timeseries"] as const,
  },
  appliedRecommendations: {
    all: (projectId: string) =>
      ["projects", projectId, "shadow", "recommendations", "applied"] as const,
  },
  budget: {
    status: (projectId: string) =>
      ["projects", projectId, "budget"] as const,
    department: (projectId: string, deptId: string) =>
      ["projects", projectId, "departments", deptId, "budget"] as const,
  },
  routingDecisions: {
    all: (projectId: string) =>
      ["projects", projectId, "routing", "decisions"] as const,
  },
  costEstimate: {
    query: (projectId: string, model: string) =>
      ["projects", projectId, "costs", "estimate", model] as const,
  },
  operationsSummary: {
    all: (projectId: string) =>
      ["projects", projectId, "operations", "summary"] as const,
  },
  deptModelRouting: {
    all: (projectId: string, deptId: string) =>
      ["projects", projectId, "departments", deptId, "model-routing"] as const,
  },
  timeline: {
    detail: (projectId: string, deptId: string, taskId: string) =>
      [
        "projects",
        projectId,
        "departments",
        deptId,
        "tasks",
        taskId,
        "timeline",
      ] as const,
  },
  agentProfile: {
    detail: (projectId: string, deptId: string, agentId: string) =>
      [
        "projects",
        projectId,
        "departments",
        deptId,
        "agents",
        agentId,
        "profile",
      ] as const,
  },
  learningFeedback: {
    routing: (projectId: string) =>
      ["projects", projectId, "learning", "routing-feedback"] as const,
  },
  suggestions: {
    all: (projectId: string) =>
      ["projects", projectId, "suggestions"] as const,
    history: (projectId: string) =>
      ["projects", projectId, "suggestions", "history"] as const,
    stats: (projectId: string) =>
      ["projects", projectId, "suggestions", "stats"] as const,
    impacts: (projectId: string) =>
      ["projects", projectId, "suggestions", "impacts"] as const,
  },
  alerts: {
    all: (projectId: string) =>
      ["projects", projectId, "alerts"] as const,
  },
  workload: {
    department: (projectId: string, deptId: string) =>
      ["projects", projectId, "departments", deptId, "workload"] as const,
  },
  deadlocks: {
    all: (projectId: string) =>
      ["projects", projectId, "deadlocks"] as const,
  },
  workflowTemplates: {
    all: (projectId: string) =>
      ["projects", projectId, "workflow-templates"] as const,
    detail: (projectId: string, templateId: string) =>
      ["projects", projectId, "workflow-templates", templateId] as const,
  },
  healthReports: {
    all: (projectId: string) =>
      ["projects", projectId, "health-reports"] as const,
  },
  evolution: {
    analysis: (projectId: string) =>
      ["projects", projectId, "learning", "evolution", "analysis"] as const,
  },
};
