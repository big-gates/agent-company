import type { QueryClient } from "@tanstack/react-query";

import { isDashboardDirectiveSubmitDisabled } from "@/app/composition/dashboard/directive/dashboard-directive-flow-helpers";
import { useDashboardDirectiveActions } from "./use-dashboard-directive-actions";
import { useDashboardDirectiveFormState } from "./use-dashboard-directive-form-state";

type UseDashboardDirectiveFlowParams = {
  normalizedWorkdir: string;
  hasChiefTarget: boolean;
  queryClient: QueryClient;
  selectedGroupId: string;
  setDirectiveMessage: (message: string) => void;
  toUiErrorMessage: (error: unknown, fallback: string) => string;
};

export function useDashboardDirectiveFlow({
  normalizedWorkdir,
  hasChiefTarget,
  queryClient,
  selectedGroupId,
  setDirectiveMessage,
  toUiErrorMessage,
}: UseDashboardDirectiveFlowParams) {
  const directiveFormState = useDashboardDirectiveFormState();
  const {
    canSubmitSimpleDraft,
    directiveComplexityWarning,
    directiveInputMode,
    directiveInstruction,
    directiveInstructionTrimmed,
    directiveOperatingMode,
    directivePriority,
    directiveRiskLevel,
    handleDirectiveInstructionChange,
    handleDirectiveModeChange,
    handleScopeReviewedChange,
    handleSimpleDraftGoalChange,
    handleSimpleDraftNonGoalsChange,
    handleSimpleDraftTargetFilesChange,
    handleSimpleDraftVerificationCommandsChange,
    handleVerificationReviewedChange,
    hasSimpleDraftReady,
    isSimpleDirectiveMode,
    setDirectiveComplexityWarning,
    setDirectiveInstruction,
    setDirectiveOperatingMode,
    setDirectivePriority,
    setDirectiveRiskLevel,
    setSimpleDirectiveDraft,
    setSimpleDirectiveDraftEdit,
    setSimpleDraftChecklist,
    simpleDirectiveDraft,
    simpleDirectiveDraftEdit,
    simpleDraftChecklist,
  } = directiveFormState;

  const {
    draftDirectiveMutation,
    handleDirectiveHeroSubmit,
    handleRegenerateSimpleDraft,
    submitDirectiveMutation,
  } = useDashboardDirectiveActions({
    canSubmitSimpleDraft,
    directiveInstructionTrimmed,
    directiveOperatingMode,
    directivePriority,
    directiveRiskLevel,
    hasChiefTarget,
    hasSimpleDraftReady,
    isSimpleDirectiveMode,
    normalizedWorkdir,
    queryClient,
    selectedGroupId,
    setDirectiveComplexityWarning,
    setDirectiveInstruction,
    setDirectiveMessage,
    setSimpleDirectiveDraft,
    setSimpleDirectiveDraftEdit,
    setSimpleDraftChecklist,
    simpleDirectiveDraft,
    simpleDirectiveDraftEdit,
    toUiErrorMessage,
  });

  const directiveSubmitDisabled = isDashboardDirectiveSubmitDisabled({
    canSubmitSimpleDraft,
    draftDirectivePending: draftDirectiveMutation.isPending,
    hasChiefTarget,
    hasSimpleDraftReady,
    isSimpleDirectiveMode,
    normalizedWorkdir,
    submitDirectivePending: submitDirectiveMutation.isPending,
  });

  return {
    canSubmitSimpleDraft,
    directiveComplexityWarning,
    directiveInputMode,
    directiveInstruction,
    directiveInstructionTrimmed,
    directiveOperatingMode,
    directivePriority,
    directiveRiskLevel,
    directiveSubmitDisabled,
    draftDirectiveMutation,
    handleDirectiveHeroSubmit,
    handleDirectiveInstructionChange,
    handleDirectiveModeChange,
    handleRegenerateSimpleDraft,
    handleScopeReviewedChange,
    handleSimpleDraftGoalChange,
    handleSimpleDraftNonGoalsChange,
    handleSimpleDraftTargetFilesChange,
    handleSimpleDraftVerificationCommandsChange,
    handleVerificationReviewedChange,
    hasSimpleDraftReady,
    isSimpleDirectiveMode,
    setDirectiveInstruction,
    setDirectiveOperatingMode,
    setDirectivePriority,
    setDirectiveRiskLevel,
    simpleDirectiveDraft,
    simpleDirectiveDraftEdit,
    simpleDraftChecklist,
    submitDirectiveMutation,
  };
}
