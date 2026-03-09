import { type QueryClient } from "@tanstack/react-query";
import { useEffect, useState } from "react";

import {
  applyDashboardFollowUpDraft,
} from "@/app/composition/dashboard/stage/dashboard-stage-coordination-helpers";
import { type StageInboxItem } from "@/app/composition/dashboard/stage/dashboard-stage-workflow";
import { useDashboardAutoFollowUp } from "@/app/composition/dashboard/stage/use-dashboard-auto-follow-up";
import { useDashboardStageCoordinationDerivations } from "@/app/composition/dashboard/stage/use-dashboard-stage-coordination-derivations";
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

  useEffect(() => {
    if (stageCoordinationDerivations.runtimeStageContext.currentStage) {
      setFocusedStage(stageCoordinationDerivations.runtimeStageContext.currentStage);
    }
  }, [stageCoordinationDerivations.runtimeStageContext.currentStage]);

  const applyFollowUpDraft = () => {
    applyDashboardFollowUpDraft({
      directiveDraft: compoundFollowUpSuggestion?.directiveDraft,
      setDirectiveInstruction,
      setDirectiveMessage,
    });
  };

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
