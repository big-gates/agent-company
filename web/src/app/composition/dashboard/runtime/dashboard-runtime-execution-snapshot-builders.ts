import { mergeAgentActivityHistory } from "@/app/composition/dashboard/runtime/dashboard-runtime-execution-snapshot-history-helpers";
import type {
  AgentExecutionSnapshot,
  AgentExecutionStatus,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-execution-snapshot-model";
import {
  buildAgentExecutionSummary,
  buildBranchColorMap,
  compareAgentExecutionSnapshots,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-execution-snapshot-presentation-helpers";
import type { Agent } from "@/features/agent-management/model/types";
import type { RuntimeEvent } from "@/features/runtime-control/model/runtime-types";

export type { AgentExecutionSnapshot, AgentExecutionStatus };

export function buildAgentExecutionSnapshot({
  activityNowMs,
  agent,
  agentActivityHistoryMap,
  agentBusy,
  agentEventsMap,
}: {
  activityNowMs: number;
  agent: Agent;
  agentActivityHistoryMap: Record<string, RuntimeEvent[]>;
  agentBusy: Record<string, string>;
  agentEventsMap: Record<string, RuntimeEvent>;
}): AgentExecutionSnapshot {
  const latestEvent = agentEventsMap[agent.id] ?? agentEventsMap[agent.roleName];
  const history = mergeAgentActivityHistory(agentActivityHistoryMap, agent.id, agent.roleName);

  return {
    agentId: agent.id,
    history,
    ...buildAgentExecutionSummary({
      activityNowMs,
      busyRequestId: agentBusy[agent.id],
      latestEvent,
    }),
  };
}

export { buildBranchColorMap, compareAgentExecutionSnapshots };
