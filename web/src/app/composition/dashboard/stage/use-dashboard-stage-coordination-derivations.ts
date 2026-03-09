import { type QueryClient } from "@tanstack/react-query";
import { useMemo } from "react";

import { buildDashboardStageCoordinationPresentation } from "@/app/composition/dashboard/stage/dashboard-stage-coordination-derivation-helpers";
import {
  resolveDashboardRuntimeSnapshot,
} from "@/app/composition/dashboard/stage/dashboard-stage-coordination-helpers";
import { buildDashboardStageContext } from "@/app/composition/dashboard/runtime/dashboard-runtime-stage-context";
import type { StageInboxItem } from "@/app/composition/dashboard/stage/dashboard-stage-workflow";
import type { RuntimeSnapshot } from "@/features/runtime-control/model/runtime-types";

interface UseDashboardStageCoordinationDerivationsParams {
  activeApprovalItemId: string | null;
  activityNowMs: number;
  approveInboxItem: (item: StageInboxItem) => void;
  isApproving: boolean;
  normalizedWorkdir: string;
  queryClient: QueryClient;
  runtimeStatus: RuntimeSnapshot | undefined;
  setDirectiveInstruction: (directive: string) => void;
  setDirectiveMessage: (message: string) => void;
}

export function useDashboardStageCoordinationDerivations({
  activeApprovalItemId,
  activityNowMs,
  approveInboxItem,
  isApproving,
  normalizedWorkdir,
  queryClient,
  runtimeStatus,
  setDirectiveInstruction,
  setDirectiveMessage,
}: UseDashboardStageCoordinationDerivationsParams) {
  const runtimeSnapshot = resolveDashboardRuntimeSnapshot({
    normalizedWorkdir,
    queryClient,
    runtimeStatus,
  });

  const runtimeStageContext = useMemo(
    () => buildDashboardStageContext(runtimeSnapshot),
    [runtimeSnapshot],
  );

  const stagePresentation = useMemo(
    () =>
      buildDashboardStageCoordinationPresentation({
        activeApprovalItemId,
        activityNowMs,
        approveInboxItem,
        isApproving,
        runtimeStageContext,
        setDirectiveInstruction,
        setDirectiveMessage,
      }),
    [
      activeApprovalItemId,
      activityNowMs,
      approveInboxItem,
      isApproving,
      runtimeStageContext,
      setDirectiveInstruction,
      setDirectiveMessage,
    ],
  );

  return {
    runtimeSnapshot,
    runtimeStageContext,
    ...stagePresentation,
  };
}
