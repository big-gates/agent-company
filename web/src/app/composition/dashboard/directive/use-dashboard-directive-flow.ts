import type { QueryClient } from "@tanstack/react-query";

import { isDashboardDirectiveSubmitDisabled } from "@/app/composition/dashboard/directive/dashboard-directive-flow-helpers";
import { useDashboardDirectiveActions } from "./use-dashboard-directive-actions";
import { useDashboardDirectiveFormState } from "./use-dashboard-directive-form-state";

type UseDashboardDirectiveFlowParams = {
  normalizedWorkdir: string;
  hasChiefTarget: boolean;
  queryClient: QueryClient;
  selectedChiefAgentId: string;
  selectedGroupId: string;
  setDirectiveMessage: (message: string) => void;
  toUiErrorMessage: (error: unknown, fallback: string) => string;
};

export function useDashboardDirectiveFlow({
  normalizedWorkdir,
  hasChiefTarget,
  queryClient,
  selectedChiefAgentId,
  selectedGroupId,
  setDirectiveMessage,
  toUiErrorMessage,
}: UseDashboardDirectiveFlowParams) {
  const directiveFormState = useDashboardDirectiveFormState();
  const {
    directiveComplexityWarning,
    directiveInstruction,
    directiveInstructionTrimmed,
    directiveOperatingMode,
    handleDirectiveInstructionChange,
    setDirectiveComplexityWarning,
    setDirectiveInstruction,
    setDirectiveOperatingMode,
  } = directiveFormState;

  const {
    handleDirectiveHeroSubmit,
    submitDirectiveMutation,
  } = useDashboardDirectiveActions({
    directiveInstructionTrimmed,
    directiveOperatingMode,
    hasChiefTarget,
    normalizedWorkdir,
    queryClient,
    selectedChiefAgentId,
    selectedGroupId,
    setDirectiveComplexityWarning,
    setDirectiveInstruction,
    setDirectiveMessage,
    toUiErrorMessage,
  });

  const directiveSubmitDisabled = isDashboardDirectiveSubmitDisabled({
    directiveInstructionTrimmed,
    hasChiefTarget,
    normalizedWorkdir,
    submitDirectivePending: submitDirectiveMutation.isPending,
  });

  return {
    directiveComplexityWarning,
    directiveInstruction,
    directiveInstructionTrimmed,
    directiveOperatingMode,
    directiveSubmitDisabled,
    handleDirectiveHeroSubmit,
    handleDirectiveInstructionChange,
    setDirectiveInstruction,
    setDirectiveOperatingMode,
    submitDirectiveMutation,
  };
}
