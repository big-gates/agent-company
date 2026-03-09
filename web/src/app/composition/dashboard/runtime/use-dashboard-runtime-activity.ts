import { type QueryClient } from "@tanstack/react-query";
import { type Dispatch, type SetStateAction } from "react";

import { useDashboardRuntimeActivityDerivations } from "@/app/composition/dashboard/runtime/use-dashboard-runtime-activity-derivations";
import { useDashboardRuntimeActivityState } from "@/app/composition/dashboard/runtime/use-dashboard-runtime-activity-state";
import { useDashboardRuntimePulses } from "@/app/composition/dashboard/runtime/use-dashboard-runtime-pulses";
import { useDashboardRuntimeStream } from "@/app/composition/dashboard/runtime/use-dashboard-runtime-stream";
import type { Agent } from "@/features/agent-management/model/types";

type UseDashboardRuntimeActivityParams = {
  normalizedWorkdir: string;
  agents: Agent[] | undefined;
  agentBusy: Record<string, string>;
  queryClient: QueryClient;
  incrementReportRefetchKey: () => void;
  setDirectiveMessage: (message: string) => void;
  setSelectedChiefGroupId: Dispatch<SetStateAction<string>>;
};

export function useDashboardRuntimeActivity({
  normalizedWorkdir,
  agents,
  agentBusy,
  queryClient,
  incrementReportRefetchKey,
  setDirectiveMessage,
  setSelectedChiefGroupId,
}: UseDashboardRuntimeActivityParams) {
  const runtimeActivityState = useDashboardRuntimeActivityState();

  useDashboardRuntimeStream({
    incrementReportRefetchKey,
    normalizedWorkdir,
    queryClient,
    resetPreviousActivity: () => {
      runtimeActivityState.previousActivityRef.current = {};
    },
    setAgentActivityHistoryMap: runtimeActivityState.setAgentActivityHistoryMap,
    setAgentActivityMap: runtimeActivityState.setAgentActivityMap,
    setAgentProgressMap: runtimeActivityState.setAgentProgressMap,
    setCommandPulses: runtimeActivityState.setCommandPulses,
    setDirectiveMessage,
    setReceivingState: runtimeActivityState.setReceivingState,
    setReportingPulses: runtimeActivityState.setReportingPulses,
    setSelectedChiefGroupId,
  });

  const runtimeActivityDerivations = useDashboardRuntimeActivityDerivations({
    activityNowMs: runtimeActivityState.activityNowMs,
    agentActivityHistoryMap: runtimeActivityState.agentActivityHistoryMap,
    agentActivityMap: runtimeActivityState.agentActivityMap,
    agentBusy,
    agents,
  });

  useDashboardRuntimePulses({
    agentEventsMap: runtimeActivityDerivations.agentEventsMap,
    agents,
    previousActivityRef: runtimeActivityState.previousActivityRef,
    setCommandPulses: runtimeActivityState.setCommandPulses,
    setReceivingState: runtimeActivityState.setReceivingState,
    setReportingPulses: runtimeActivityState.setReportingPulses,
  });

  return {
    activityNowMs: runtimeActivityState.activityNowMs,
    agentEventsMap: runtimeActivityDerivations.agentEventsMap,
    agentExecutionSnapshots: runtimeActivityDerivations.agentExecutionSnapshots,
    agentExecutionSummaryMap: runtimeActivityDerivations.agentExecutionSummaryMap,
    agentProgressMap: runtimeActivityState.agentProgressMap,
    branchColorMap: runtimeActivityDerivations.branchColorMap,
    commandPulses: runtimeActivityState.commandPulses,
    executionStatusCounts: runtimeActivityDerivations.executionStatusCounts,
    receivingState: runtimeActivityState.receivingState,
    reportingPulses: runtimeActivityState.reportingPulses,
  };
}
