import { listAgents } from "@/features/agent-management/api/agents-api";
import { listCommunicationLogs } from "@/features/communication-log/api/logs-api";
import { listGoalCards } from "@/features/goal-board/api/goals-api";

export interface DashboardPageSummary {
  agentCount: number;
  blockedGoalCount: number;
  goalCount: number;
  logCount: number;
}

export async function dashboardLoader(): Promise<DashboardPageSummary> {
  const [agents, logs, goals] = await Promise.all([
    listAgents(),
    listCommunicationLogs(),
    listGoalCards(),
  ]);

  return {
    agentCount: agents.length,
    blockedGoalCount: goals.filter((goal) => goal.status === "blocked").length,
    goalCount: goals.length,
    logCount: logs.length,
  };
}
