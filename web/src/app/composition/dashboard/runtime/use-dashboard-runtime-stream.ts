import type { DashboardRuntimeStreamParams } from "@/app/composition/dashboard/runtime/dashboard-runtime-stream-model";
import { useDashboardRuntimeSocketConnection } from "@/app/composition/dashboard/runtime/use-dashboard-runtime-socket-connection";
import { useDashboardRuntimeStreamReset } from "@/app/composition/dashboard/runtime/use-dashboard-runtime-stream-reset";

export function useDashboardRuntimeStream({
  incrementReportRefetchKey,
  normalizedWorkdir,
  queryClient,
  resetPreviousActivity,
  setAgentActivityHistoryMap,
  setAgentActivityMap,
  setAgentProgressMap,
  setCommandPulses,
  setDirectiveMessage,
  setReceivingState,
  setReportingPulses,
  setSelectedChiefGroupId,
}: DashboardRuntimeStreamParams) {
  useDashboardRuntimeStreamReset({
    normalizedWorkdir,
    resetPreviousActivity,
    setAgentActivityHistoryMap,
    setAgentActivityMap,
    setAgentProgressMap,
    setCommandPulses,
    setReceivingState,
    setReportingPulses,
  });

  useDashboardRuntimeSocketConnection({
    incrementReportRefetchKey,
    normalizedWorkdir,
    queryClient,
    resetPreviousActivity,
    setAgentActivityHistoryMap,
    setAgentActivityMap,
    setAgentProgressMap,
    setCommandPulses,
    setDirectiveMessage,
    setReceivingState,
    setReportingPulses,
    setSelectedChiefGroupId,
  });
}
