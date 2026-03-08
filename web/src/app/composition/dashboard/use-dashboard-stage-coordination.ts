import { type QueryClient } from "@tanstack/react-query";
import { useEffect, useMemo, useState } from "react";

import { buildDashboardStageContext } from "@/app/composition/dashboard/dashboard-runtime-stage-context";
import {
  buildDashboardApprovalInboxItems,
  buildDashboardCycleStageItems,
  buildStageSummaryText,
} from "@/app/composition/dashboard/dashboard-stage-presentation";
import {
  isApprovalGateBlockedItem,
  type StageInboxItem,
} from "@/app/composition/dashboard/dashboard-stage-workflow";
import { useDashboardAutoFollowUp } from "@/app/composition/dashboard/use-dashboard-auto-follow-up";
import type { RuntimeSnapshot } from "@/features/runtime-control/model/runtime-types";
import type { ExecutionStage } from "@/features/runtime-control/model/runtime-stage";
import { queryKeys } from "@/shared/api/query-keys";

type UseDashboardStageCoordinationParams = {
  activeApprovalItemId: string | null;
  activityNowMs: number;
  approveInboxItem: (item: StageInboxItem) => void;
  hasChiefTarget: boolean;
  isApproving: boolean;
  isSubmitDirectivePending: boolean;
  normalizedWorkdir: string;
  queryClient: QueryClient;
  runtimeStatus: RuntimeSnapshot | undefined;
  setDirectiveInstruction: (directive: string) => void;
  setDirectiveMessage: (message: string) => void;
  submitDirective: (instruction: string) => Promise<{ directiveId: string }>;
};

export function useDashboardStageCoordination({
  activeApprovalItemId,
  activityNowMs,
  approveInboxItem,
  hasChiefTarget,
  isApproving,
  isSubmitDirectivePending,
  normalizedWorkdir,
  queryClient,
  runtimeStatus,
  setDirectiveInstruction,
  setDirectiveMessage,
  submitDirective,
}: UseDashboardStageCoordinationParams) {
  const [focusedStage, setFocusedStage] = useState<ExecutionStage>("PLAN");

  const runtimeSnapshot =
    runtimeStatus ??
    (normalizedWorkdir
      ? (queryClient.getQueryData(
          queryKeys.runtime.status(normalizedWorkdir),
        ) as RuntimeSnapshot | undefined)
      : undefined);

  const runtimeStageContext = useMemo(
    () => buildDashboardStageContext(runtimeSnapshot),
    [runtimeSnapshot],
  );

  const shouldShowAdvancedRecoveryWarning =
    runtimeStageContext.currentStage === "WORK" &&
    !runtimeStageContext.isCycleCompleted;

  const activeWorkIdForLock = runtimeStageContext.activeWorkId?.trim();
  const isAdvancedOptionLocked = runtimeStageContext.inbox.some((item) => {
    if (!isApprovalGateBlockedItem(item)) {
      return false;
    }
    if (!activeWorkIdForLock) {
      return true;
    }
    return item.workId.trim() === activeWorkIdForLock;
  });

  const {
    autoFollowUpEnabled,
    autoFollowUpHintText,
    autoFollowUpStopAfterCurrent,
    canApplyFollowUpDraft,
    canEnableAutoFollowUp,
    compoundFollowUpStatusText,
    compoundFollowUpSuggestion,
    onToggleAutoFollowUp,
  } = useDashboardAutoFollowUp({
    normalizedWorkdir,
    hasChiefTarget,
    runtimeSnapshot,
    runtimeStageContext,
    isSubmitDirectivePending,
    submitDirective,
    setDirectiveMessage,
  });

  useEffect(() => {
    if (runtimeStageContext.currentStage) {
      setFocusedStage(runtimeStageContext.currentStage);
    }
  }, [runtimeStageContext.currentStage]);

  const cycleStageItems = useMemo(
    () => buildDashboardCycleStageItems(runtimeStageContext),
    [runtimeStageContext],
  );

  const stageSummaryText = buildStageSummaryText(runtimeStageContext.stageSummary);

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

  const applyFollowUpDraft = () => {
    if (!compoundFollowUpSuggestion?.directiveDraft) {
      setDirectiveMessage("반영할 후속 directive 초안이 아직 없습니다.");
      return;
    }

    setDirectiveInstruction(compoundFollowUpSuggestion.directiveDraft);
    setDirectiveMessage("COMPOUND 후속 제안을 지시 입력창에 반영했습니다.");
  };

  return {
    approvalInboxItems,
    applyFollowUpDraft,
    autoFollowUpEnabled,
    autoFollowUpHintText,
    autoFollowUpStopAfterCurrent,
    canApplyFollowUpDraft,
    canEnableAutoFollowUp,
    compoundFollowUpStatusText,
    cycleStageItems,
    focusedStage,
    isAdvancedOptionLocked,
    onToggleAutoFollowUp,
    runtimeSnapshot,
    runtimeStageContext,
    setFocusedStage,
    shouldShowAdvancedRecoveryWarning,
    stageSummaryText,
  };
}
