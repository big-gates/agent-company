import { useEffect } from "react";

import { resetDashboardRuntimeStreamState } from "@/app/composition/dashboard/runtime/dashboard-runtime-stream-helpers";
import type { DashboardRuntimeStreamParams } from "@/app/composition/dashboard/runtime/dashboard-runtime-stream-model";

export function useDashboardRuntimeStreamReset({
  normalizedWorkdir,
  resetPreviousActivity,
  setAgentActivityHistoryMap,
  setAgentActivityMap,
  setAgentProgressMap,
  setCommandPulses,
  setReceivingState,
  setReportingPulses,
}: Pick<
  DashboardRuntimeStreamParams,
  | "normalizedWorkdir"
  | "resetPreviousActivity"
  | "setAgentActivityHistoryMap"
  | "setAgentActivityMap"
  | "setAgentProgressMap"
  | "setCommandPulses"
  | "setReceivingState"
  | "setReportingPulses"
>) {
  useEffect(() => {
    resetDashboardRuntimeStreamState({
      resetPreviousActivity,
      setAgentActivityHistoryMap,
      setAgentActivityMap,
      setAgentProgressMap,
      setCommandPulses,
      setReceivingState,
      setReportingPulses,
    });
  }, [
    normalizedWorkdir,
    resetPreviousActivity,
    setAgentActivityHistoryMap,
    setAgentActivityMap,
    setAgentProgressMap,
    setCommandPulses,
    setReceivingState,
    setReportingPulses,
  ]);
}
