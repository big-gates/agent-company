import type { QueryClient } from "@tanstack/react-query";

import type { RuntimeOperatingMode } from "@/features/runtime-control/model/runtime-types";
import { useDashboardDirectiveMutations } from "./use-dashboard-directive-mutations";

interface UseDashboardDirectiveActionsParams {
  directiveInstructionTrimmed: string;
  directiveOperatingMode: RuntimeOperatingMode;
  hasChiefTarget: boolean;
  normalizedWorkdir: string;
  queryClient: QueryClient;
  selectedChiefAgentId: string;
  selectedGroupId: string;
  setDirectiveComplexityWarning: (warning: string | null) => void;
  setDirectiveInstruction: (instruction: string) => void;
  setDirectiveMessage: (message: string) => void;
  toUiErrorMessage: (error: unknown, fallback: string) => string;
}

export function useDashboardDirectiveActions({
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
}: UseDashboardDirectiveActionsParams) {
  const { submitDirectiveMutation } = useDashboardDirectiveMutations({
    directiveOperatingMode,
    normalizedWorkdir,
    queryClient,
    selectedChiefAgentId,
    selectedGroupId,
    setDirectiveComplexityWarning,
    setDirectiveInstruction,
    setDirectiveMessage,
    toUiErrorMessage,
  });

  const handleDirectiveHeroSubmit = () => {
    if (!directiveInstructionTrimmed || !normalizedWorkdir) {
      return;
    }

    if (!hasChiefTarget) {
      setDirectiveMessage("Directive 실행 전 orchestrator 에이전트를 최소 1명 생성해 주세요.");
      return;
    }

    submitDirectiveMutation.mutate(directiveInstructionTrimmed);
  };

  return {
    handleDirectiveHeroSubmit,
    submitDirectiveMutation,
  };
}
