import { type QueryClient } from "@tanstack/react-query";

import { type StageInboxItem } from "@/app/composition/dashboard/stage/dashboard-stage-workflow";
import { useDashboardAutoFollowUp } from "@/app/composition/dashboard/stage/use-dashboard-auto-follow-up";
import { useDashboardFocusedStage } from "@/app/composition/dashboard/stage/use-dashboard-focused-stage";
import { useDashboardFollowUpDraft } from "@/app/composition/dashboard/stage/use-dashboard-follow-up-draft";
import { useDashboardStageCoordinationDerivations } from "@/app/composition/dashboard/stage/use-dashboard-stage-coordination-derivations";
import type { RuntimeSnapshot } from "@/features/runtime-control/model/runtime-types";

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
  const stageCoordinationDerivations = useDashboardStageCoordinationDerivations({
    activeApprovalItemId,
    activityNowMs,
    approveInboxItem,
    isApproving,
    normalizedWorkdir,
    queryClient,
    runtimeStatus,
    setDirectiveInstruction,
    setDirectiveMessage,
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
    runtimeSnapshot: stageCoordinationDerivations.runtimeSnapshot,
    runtimeStageContext: stageCoordinationDerivations.runtimeStageContext,
    isSubmitDirectivePending,
    submitDirective,
    setDirectiveMessage,
  });

  const { focusedStage, setFocusedStage } = useDashboardFocusedStage(
    stageCoordinationDerivations.runtimeStageContext.currentStage,
  );
  const applyFollowUpDraft = useDashboardFollowUpDraft({
    compoundFollowUpSuggestion,
    setDirectiveInstruction,
    setDirectiveMessage,
  });

  return {
    approvalInboxItems: stageCoordinationDerivations.approvalInboxItems,
    applyFollowUpDraft,
    autoFollowUpEnabled,
    autoFollowUpHintText,
    autoFollowUpStopAfterCurrent,
    canApplyFollowUpDraft,
    canEnableAutoFollowUp,
    compoundFollowUpStatusText,
    cycleStageItems: stageCoordinationDerivations.cycleStageItems,
    focusedStage,
    isAdvancedOptionLocked: stageCoordinationDerivations.isAdvancedOptionLocked,
    onToggleAutoFollowUp,
    runtimeSnapshot: stageCoordinationDerivations.runtimeSnapshot,
    runtimeStageContext: stageCoordinationDerivations.runtimeStageContext,
    setFocusedStage,
    shouldShowAdvancedRecoveryWarning:
      stageCoordinationDerivations.shouldShowAdvancedRecoveryWarning,
    stageSummaryText: stageCoordinationDerivations.stageSummaryText,
  };
}
