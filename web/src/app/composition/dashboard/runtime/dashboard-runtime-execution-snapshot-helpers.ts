import type { Agent } from "@/features/agent-management/model/types";
import type { RuntimeEvent } from "@/features/runtime-control/model/runtime-types";
import {
  buildAgentExecutionSnapshot,
  buildBranchColorMap,
  compareAgentExecutionSnapshots,
  type AgentExecutionSnapshot,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-execution-snapshot-builders";

export type { AgentExecutionSnapshot, AgentExecutionStatus } from "@/app/composition/dashboard/runtime/dashboard-runtime-execution-snapshot-builders";

export function buildAgentExecutionSnapshots({
  activityNowMs,
  agentActivityHistoryMap,
  agentBusy,
  agentEventsMap,
  agents,
}: {
  activityNowMs: number;
  agentActivityHistoryMap: Record<string, RuntimeEvent[]>;
  agentBusy: Record<string, string>;
  agentEventsMap: Record<string, RuntimeEvent>;
  agents: Agent[] | undefined;
}): AgentExecutionSnapshot[] {
  return (agents ?? [])
    .map((agent) =>
      buildAgentExecutionSnapshot({
        activityNowMs,
        agent,
        agentActivityHistoryMap,
        agentBusy,
        agentEventsMap,
      }),
    )
    .sort(compareAgentExecutionSnapshots);
}

export function buildExecutionStatusCounts(agentExecutionSnapshots: AgentExecutionSnapshot[]) {
  return agentExecutionSnapshots.reduce(
    (acc, snapshot) => {
      acc.total += 1;
      acc[snapshot.status] += 1;
      return acc;
    },
    { total: 0, busy: 0, active: 0, idle: 0 },
  );
}
export { buildBranchColorMap };
