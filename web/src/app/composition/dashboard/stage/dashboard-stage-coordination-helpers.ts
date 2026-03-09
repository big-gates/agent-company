import type { QueryClient } from "@tanstack/react-query";

import { buildDashboardStageContext } from "@/app/composition/dashboard/runtime/dashboard-runtime-stage-context";
import { isApprovalGateBlockedItem } from "@/app/composition/dashboard/stage/dashboard-stage-workflow";
import type { RuntimeSnapshot } from "@/features/runtime-control/model/runtime-types";
import { queryKeys } from "@/shared/api/query-keys";

type DashboardStageContext = ReturnType<typeof buildDashboardStageContext>;

export function resolveDashboardRuntimeSnapshot({
  normalizedWorkdir,
  queryClient,
  runtimeStatus,
}: {
  normalizedWorkdir: string;
  queryClient: QueryClient;
  runtimeStatus: RuntimeSnapshot | undefined;
}) {
  return (
    runtimeStatus ??
    (normalizedWorkdir
      ? (queryClient.getQueryData(
          queryKeys.runtime.status(normalizedWorkdir),
        ) as RuntimeSnapshot | undefined)
      : undefined)
  );
}

export function shouldShowDashboardAdvancedRecoveryWarning(
  runtimeStageContext: DashboardStageContext,
) {
  return (
    runtimeStageContext.currentStage === "WORK" &&
    !runtimeStageContext.isCycleCompleted
  );
}

export function isDashboardAdvancedOptionLocked(
  runtimeStageContext: DashboardStageContext,
) {
  const activeWorkIdForLock = runtimeStageContext.activeWorkId?.trim();

  return runtimeStageContext.inbox.some((item) => {
    if (!isApprovalGateBlockedItem(item)) {
      return false;
    }

    if (!activeWorkIdForLock) {
      return true;
    }

    return item.workId.trim() === activeWorkIdForLock;
  });
}

export function applyDashboardFollowUpDraft({
  directiveDraft,
  setDirectiveInstruction,
  setDirectiveMessage,
}: {
  directiveDraft: string | undefined;
  setDirectiveInstruction: (directive: string) => void;
  setDirectiveMessage: (message: string) => void;
}) {
  if (!directiveDraft) {
    setDirectiveMessage("반영할 후속 directive 초안이 아직 없습니다.");
    return;
  }

  setDirectiveInstruction(directiveDraft);
  setDirectiveMessage("COMPOUND 후속 제안을 지시 입력창에 반영했습니다.");
}
