import { type QueryClient } from "@tanstack/react-query";
import { useMemo } from "react";

import {
  isDashboardAdvancedOptionLocked,
  resolveDashboardRuntimeSnapshot,
  shouldShowDashboardAdvancedRecoveryWarning,
} from "@/app/composition/dashboard/stage/dashboard-stage-coordination-helpers";
import {
  buildDashboardApprovalInboxItems,
  buildDashboardCycleStageItems,
  buildStageSummaryText,
} from "@/app/composition/dashboard/stage/dashboard-stage-presentation";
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

  const cycleStageItems = useMemo(
    () => buildDashboardCycleStageItems(runtimeStageContext),
    [runtimeStageContext],
  );

  const approvalInboxItems = useMemo(
    () =>
      buildDashboardApprovalInboxItems({
        inbox: runtimeStageContext.inbox,
        activeStatus: runtimeStageContext.activeStatus,
        activityNowMs,
        activeApprovalItemId,
        isApproving,
        onDraftDirective: (directiveTemplate, item) => {
          setDirectiveInstruction(directiveTemplate);
          setDirectiveMessage(`${item.workId} 대응 지시 템플릿을 입력했습니다.`);
        },
        onApprove: approveInboxItem,
      }),
    [
      runtimeStageContext.inbox,
      runtimeStageContext.activeStatus,
      activityNowMs,
      activeApprovalItemId,
      isApproving,
      approveInboxItem,
      setDirectiveInstruction,
      setDirectiveMessage,
    ],
  );

  return {
    approvalInboxItems,
    cycleStageItems,
    isAdvancedOptionLocked: isDashboardAdvancedOptionLocked(runtimeStageContext),
    runtimeSnapshot,
    runtimeStageContext,
    shouldShowAdvancedRecoveryWarning:
      shouldShowDashboardAdvancedRecoveryWarning(runtimeStageContext),
    stageSummaryText: buildStageSummaryText(runtimeStageContext.stageSummary),
  };
}
