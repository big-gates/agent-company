import type { Agent } from "@/features/agent-management/model/types";
import type { RuntimeEvent } from "@/features/runtime-control/model/runtime-types";

export function buildCurrentActivityMap(
  agents: Agent[] | undefined,
  agentEventsMap: Record<string, RuntimeEvent>,
) {
  const currentActivity: Record<string, boolean> = {};

  (agents ?? []).forEach((agent) => {
    currentActivity[agent.id] =
      !!agentEventsMap[agent.id] || !!agentEventsMap[agent.roleName];
  });

  return currentActivity;
}

export function resolveNewlyReportingAgents(
  agents: Agent[] | undefined,
  currentActivity: Record<string, boolean>,
  previousActivity: Record<string, boolean>,
) {
  return (agents ?? []).filter((agent) => {
    const wasActive = previousActivity[agent.id];
    const isActive = currentActivity[agent.id];
    return Boolean(wasActive && !isActive && agent.reportsTo);
  });
}

export function resolveNewlyActivatedCommandTargets(
  agents: Agent[] | undefined,
  currentActivity: Record<string, boolean>,
  previousActivity: Record<string, boolean>,
) {
  return (agents ?? []).flatMap((agent) => {
    const wasActive = previousActivity[agent.id];
    const isActive = currentActivity[agent.id];
    if (wasActive || !isActive) {
      return [];
    }

    return (agents ?? [])
      .filter((report) => report.reportsTo === agent.id)
      .map((report) => ({ from: agent.id, to: report.id }));
  });
}
