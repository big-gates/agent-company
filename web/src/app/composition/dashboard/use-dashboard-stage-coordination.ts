import { type QueryClient } from "@tanstack/react-query";
import { useEffect, useMemo, useState } from "react";

import {
  applyDashboardFollowUpDraft,
  isDashboardAdvancedOptionLocked,
  resolveDashboardRuntimeSnapshot,
  shouldShowDashboardAdvancedRecoveryWarning,
} from "@/app/composition/dashboard/dashboard-stage-coordination-helpers";
import { buildDashboardStageContext } from "@/app/composition/dashboard/dashboard-runtime-stage-context";
import {
  buildDashboardApprovalInboxItems,
  buildDashboardCycleStageItems,
  buildStageSummaryText,
} from "@/app/composition/dashboard/dashboard-stage-presentation";
import { type StageInboxItem } from "@/app/composition/dashboard/dashboard-stage-workflow";
import { useDashboardAutoFollowUp } from "@/app/composition/dashboard/use-dashboard-auto-follow-up";
import type { RuntimeSnapshot } from "@/features/runtime-control/model/runtime-types";
import type { ExecutionStage } from "@/features/runtime-control/model/runtime-stage";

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

  const runtimeSnapshot = resolveDashboardRuntimeSnapshot({
    normalizedWorkdir,
    queryClient,
    runtimeStatus,
  });

  const runtimeStageContext = useMemo(
    () => buildDashboardStageContext(runtimeSnapshot),
    [runtimeSnapshot],
  );

  const shouldShowAdvancedRecoveryWarning =
    shouldShowDashboardAdvancedRecoveryWarning(runtimeStageContext);
  const isAdvancedOptionLocked =
    isDashboardAdvancedOptionLocked(runtimeStageContext);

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
    applyDashboardFollowUpDraft({
      directiveDraft: compoundFollowUpSuggestion?.directiveDraft,
      setDirectiveInstruction,
      setDirectiveMessage,
    });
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
