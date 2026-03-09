import { useMemo } from "react";

import {
  buildAgentExecutionSnapshots,
  buildBranchColorMap,
  buildExecutionStatusCounts,
  type AgentExecutionSnapshot,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-activity-helpers";
import type { Agent } from "@/features/agent-management/model/types";
import type { RuntimeEvent } from "@/features/runtime-control/model/runtime-types";

interface UseDashboardRuntimeActivityDerivationsParams {
  activityNowMs: number;
  agentActivityHistoryMap: Record<string, RuntimeEvent[]>;
  agentActivityMap: Record<string, RuntimeEvent>;
  agentBusy: Record<string, string>;
  agents: Agent[] | undefined;
}

export function useDashboardRuntimeActivityDerivations({
  activityNowMs,
  agentActivityHistoryMap,
  agentActivityMap,
  agentBusy,
  agents,
}: UseDashboardRuntimeActivityDerivationsParams) {
  const agentEventsMap = useMemo(() => agentActivityMap, [agentActivityMap]);

  const agentExecutionSnapshots = useMemo<AgentExecutionSnapshot[]>(() => {
    return buildAgentExecutionSnapshots({
      activityNowMs,
      agentActivityHistoryMap,
      agentBusy,
      agentEventsMap,
      agents,
    });
  }, [activityNowMs, agentActivityHistoryMap, agentBusy, agentEventsMap, agents]);

  const agentExecutionSummaryMap = useMemo(
    () =>
      Object.fromEntries(
        agentExecutionSnapshots.map((snapshot) => [snapshot.agentId, snapshot]),
      ),
    [agentExecutionSnapshots],
  );

  const executionStatusCounts = useMemo(
    () => buildExecutionStatusCounts(agentExecutionSnapshots),
    [agentExecutionSnapshots],
  );

  const branchColorMap = useMemo(() => buildBranchColorMap(agents), [agents]);

  return {
    agentEventsMap,
    agentExecutionSnapshots,
    agentExecutionSummaryMap,
    branchColorMap,
    executionStatusCounts,
  };
}
