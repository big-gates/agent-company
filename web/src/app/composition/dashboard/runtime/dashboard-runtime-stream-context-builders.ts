import type { DashboardRuntimeStreamMessageContext } from "@/app/composition/dashboard/runtime/dashboard-runtime-stream-message-helpers";
import type { DashboardRuntimeStreamParams } from "@/app/composition/dashboard/runtime/dashboard-runtime-stream-model";

export function buildDashboardRuntimeStreamMessageContext({
  incrementReportRefetchKey,
  normalizedWorkdir,
  queryClient,
  setAgentActivityHistoryMap,
  setAgentActivityMap,
  setAgentProgressMap,
  setDirectiveMessage,
  setSelectedChiefGroupId,
}: DashboardRuntimeStreamParams): DashboardRuntimeStreamMessageContext {
  return {
    incrementReportRefetchKey,
    normalizedWorkdir,
    queryClient,
    setAgentActivityHistoryMap,
    setAgentActivityMap,
    setAgentProgressMap,
    setDirectiveMessage,
    setSelectedChiefGroupId,
  };
}
