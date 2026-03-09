import type { QueryClient } from "@tanstack/react-query";

import {
  EMPTY_SIMPLE_DRAFT_CHECKLIST,
  type SimpleDirectiveDraftEditable,
  type SimpleDraftChecklist,
} from "@/app/composition/dashboard/directive/dashboard-directive-hero-types";
import {
  buildDirectiveInstructionFromSimpleDraft,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-presentation";
import type { DirectivePriority } from "@/app/composition/dashboard/directive/dashboard-directive-flow-types";
import type {
  RuntimeDirectiveDraftResponse,
  RuntimeOperatingMode,
  RuntimeRiskLevel,
} from "@/features/runtime-control/model/runtime-types";
import { useDashboardDirectiveMutations } from "./use-dashboard-directive-mutations";

interface UseDashboardDirectiveActionsParams {
  canSubmitSimpleDraft: boolean;
  directiveInstructionTrimmed: string;
  directiveOperatingMode: RuntimeOperatingMode;
  directivePriority: DirectivePriority;
  directiveRiskLevel: RuntimeRiskLevel;
  hasChiefTarget: boolean;
  hasSimpleDraftReady: boolean;
  isSimpleDirectiveMode: boolean;
  normalizedWorkdir: string;
  queryClient: QueryClient;
  selectedGroupId: string;
  setDirectiveComplexityWarning: (warning: string | null) => void;
  setDirectiveInstruction: (instruction: string) => void;
  setDirectiveMessage: (message: string) => void;
  setSimpleDirectiveDraft: (draft: RuntimeDirectiveDraftResponse | null) => void;
  setSimpleDirectiveDraftEdit: (draft: SimpleDirectiveDraftEditable | null) => void;
  setSimpleDraftChecklist: (checklist: SimpleDraftChecklist) => void;
  simpleDirectiveDraft: RuntimeDirectiveDraftResponse | null;
  simpleDirectiveDraftEdit: SimpleDirectiveDraftEditable | null;
  toUiErrorMessage: (error: unknown, fallback: string) => string;
}

export function useDashboardDirectiveActions({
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
}: UseDashboardDirectiveActionsParams) {
  const { draftDirectiveMutation, submitDirectiveMutation } = useDashboardDirectiveMutations({
    directiveOperatingMode,
    directivePriority,
    directiveRiskLevel,
    normalizedWorkdir,
    queryClient,
    selectedGroupId,
    setDirectiveComplexityWarning,
    setDirectiveInstruction,
    setDirectiveMessage,
    setSimpleDirectiveDraft,
    setSimpleDirectiveDraftEdit,
    setSimpleDraftChecklist,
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

    if (isSimpleDirectiveMode) {
      if (!hasSimpleDraftReady || !simpleDirectiveDraft || !simpleDirectiveDraftEdit) {
        draftDirectiveMutation.mutate(directiveInstructionTrimmed);
        return;
      }

      if (!canSubmitSimpleDraft) {
        setDirectiveMessage("간단 모드 실행 전 초안 확인 체크를 완료해 주세요.");
        return;
      }

      const finalInstruction = buildDirectiveInstructionFromSimpleDraft(
        simpleDirectiveDraft.sourceInstruction,
        simpleDirectiveDraftEdit,
      );
      submitDirectiveMutation.mutate(finalInstruction);
      return;
    }

    submitDirectiveMutation.mutate(directiveInstructionTrimmed);
  };

  const handleRegenerateSimpleDraft = () => {
    if (!directiveInstructionTrimmed) {
      return;
    }

    setSimpleDraftChecklist(EMPTY_SIMPLE_DRAFT_CHECKLIST);
    draftDirectiveMutation.mutate(directiveInstructionTrimmed);
  };

  return {
    draftDirectiveMutation,
    handleDirectiveHeroSubmit,
    handleRegenerateSimpleDraft,
    submitDirectiveMutation,
  };
}
