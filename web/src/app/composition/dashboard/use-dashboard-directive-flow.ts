import { useState } from "react";
import { useMutation, type QueryClient } from "@tanstack/react-query";

import {
  buildSimpleDirectiveDraftEdit,
  canSubmitDashboardSimpleDraft,
  isDashboardDirectiveSubmitDisabled,
  isDashboardSimpleDraftReady,
} from "@/app/composition/dashboard/dashboard-directive-flow-helpers";
import {
  handleDirectiveInstructionInputChange,
  handleDirectiveModeInputChange,
  handleSimpleDraftChecklistChange,
  handleSimpleDraftFieldChange,
} from "@/app/composition/dashboard/dashboard-directive-flow-state-helpers";
import {
  EMPTY_SIMPLE_DRAFT_CHECKLIST,
  type DashboardDirectiveInputMode,
  type SimpleDirectiveDraftEditable,
  type SimpleDraftChecklist,
} from "@/app/composition/dashboard/dashboard-directive-hero";
import {
  buildDirectiveInstructionFromSimpleDraft,
  toDirectiveDueBy,
} from "@/app/composition/dashboard/dashboard-runtime-presentation";
import { joinSimpleDraftItems } from "@/app/composition/dashboard/dashboard-storage";
import {
  draftRuntimeDirective,
  submitRuntimeDirective,
} from "@/features/runtime-control/api/runtime-api";
import type {
  RuntimeDirectiveDraftResponse,
  RuntimeDirectiveResponse,
  RuntimeOperatingMode,
  RuntimeRiskLevel,
} from "@/features/runtime-control/model/runtime-types";
import { queryKeys } from "@/shared/api/query-keys";

type DirectivePriority = "low" | "medium" | "high";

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
  const [directiveInstruction, setDirectiveInstruction] = useState("");
  const [directiveInputMode, setDirectiveInputMode] =
    useState<DashboardDirectiveInputMode>("simple");
  const [simpleDirectiveDraft, setSimpleDirectiveDraft] =
    useState<RuntimeDirectiveDraftResponse | null>(null);
  const [simpleDirectiveDraftEdit, setSimpleDirectiveDraftEdit] =
    useState<SimpleDirectiveDraftEditable | null>(null);
  const [simpleDraftChecklist, setSimpleDraftChecklist] = useState<SimpleDraftChecklist>(
    EMPTY_SIMPLE_DRAFT_CHECKLIST,
  );
  const [directivePriority, setDirectivePriority] = useState<DirectivePriority>("high");
  const [directiveRiskLevel, setDirectiveRiskLevel] = useState<RuntimeRiskLevel>("low");
  const [directiveOperatingMode, setDirectiveOperatingMode] =
    useState<RuntimeOperatingMode>("adaptive");
  const [directiveComplexityWarning, setDirectiveComplexityWarning] = useState<string | null>(null);

  const isSimpleDirectiveMode = directiveInputMode === "simple";
  const directiveInstructionTrimmed = directiveInstruction.trim();
  const hasSimpleDraftReady = isDashboardSimpleDraftReady({
    directiveInstructionTrimmed,
    isSimpleDirectiveMode,
    simpleDirectiveDraft,
    simpleDirectiveDraftEdit,
  });
  const canSubmitSimpleDraft = canSubmitDashboardSimpleDraft({
    hasSimpleDraftReady,
    simpleDraftChecklist,
  });

  const resetSimpleDirectiveDraftState = () => {
    setSimpleDirectiveDraft(null);
    setSimpleDirectiveDraftEdit(null);
    setSimpleDraftChecklist(EMPTY_SIMPLE_DRAFT_CHECKLIST);
  };

  const draftDirectiveMutation = useMutation({
    mutationFn: (instruction: string) =>
      draftRuntimeDirective({
        workdir: normalizedWorkdir,
        instruction,
        operatingMode: directiveOperatingMode,
        riskLevel: directiveRiskLevel,
      }),
    onSuccess: (response) => {
      setSimpleDirectiveDraft(response);
      setSimpleDirectiveDraftEdit(
        buildSimpleDirectiveDraftEdit({
          joinSimpleDraftItems,
          response,
        }),
      );
      setSimpleDraftChecklist(EMPTY_SIMPLE_DRAFT_CHECKLIST);
      setDirectiveMessage("간단 모드 초안을 생성했습니다. scope/검증을 확인한 뒤 실행해 주세요.");
    },
    onError: (error) => {
      setDirectiveMessage(
        `초안 생성 실패: ${toUiErrorMessage(error, "directive 초안 생성 중 오류가 발생했습니다.")}`,
      );
    },
  });

  const submitDirectiveMutation = useMutation({
    mutationFn: (instruction: string) =>
      submitRuntimeDirective({
        workdir: normalizedWorkdir,
        instruction,
        priority: directivePriority,
        operatingMode: directiveOperatingMode,
        riskLevel: directiveRiskLevel,
        // backend가 지시문 의미를 기반으로 orchestrator를 자동 라우팅하도록 기본값을 사용한다.
        dueBy: toDirectiveDueBy(24),
      }),
    onSuccess: (response: RuntimeDirectiveResponse) => {
      setDirectiveInstruction("");
      resetSimpleDirectiveDraftState();
      setDirectiveMessage(`Directive 등록 완료: ${response.directiveId}`);
      setDirectiveComplexityWarning(response.complexityWarning ?? null);
      void queryClient.invalidateQueries({
        queryKey: queryKeys.runtime.status(normalizedWorkdir),
      });
      void queryClient.invalidateQueries({
        queryKey: queryKeys.runtime.scalingStatus(normalizedWorkdir, selectedGroupId || "none"),
      });
    },
    onError: (error) => {
      setDirectiveComplexityWarning(null);
      setDirectiveMessage(
        `Directive 실행 실패: ${toUiErrorMessage(error, "directive 실행 중 오류가 발생했습니다.")}`,
      );
    },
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

  const handleDirectiveHeroSubmit = () => {
    const trimmed = directiveInstructionTrimmed;
    if (!trimmed || !normalizedWorkdir) {
      return;
    }

    if (!hasChiefTarget) {
      setDirectiveMessage("Directive 실행 전 orchestrator 에이전트를 최소 1명 생성해 주세요.");
      return;
    }

    if (isSimpleDirectiveMode) {
      if (!hasSimpleDraftReady || !simpleDirectiveDraft || !simpleDirectiveDraftEdit) {
        draftDirectiveMutation.mutate(trimmed);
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

    submitDirectiveMutation.mutate(trimmed);
  };

  const handleDirectiveInstructionChange = (nextInstruction: string) => {
    handleDirectiveInstructionInputChange({
      nextInstruction,
      resetSimpleDirectiveDraftState,
      setDirectiveInstruction,
      simpleDirectiveDraft,
    });
  };

  const handleDirectiveModeChange = (mode: DashboardDirectiveInputMode) => {
    handleDirectiveModeInputChange({
      mode,
      resetSimpleDirectiveDraftState,
      setDirectiveInputMode,
    });
  };

  const handleSimpleDraftGoalChange = (value: string) => {
    handleSimpleDraftFieldChange({
      field: "goal",
      setSimpleDraftChecklist,
      setSimpleDirectiveDraftEdit,
      value,
    });
  };

  const handleSimpleDraftTargetFilesChange = (value: string) => {
    handleSimpleDraftFieldChange({
      field: "targetFilesText",
      setSimpleDraftChecklist,
      setSimpleDirectiveDraftEdit,
      value,
    });
  };

  const handleSimpleDraftVerificationCommandsChange = (value: string) => {
    handleSimpleDraftFieldChange({
      field: "verificationCommandsText",
      setSimpleDraftChecklist,
      setSimpleDirectiveDraftEdit,
      value,
    });
  };

  const handleSimpleDraftNonGoalsChange = (value: string) => {
    handleSimpleDraftFieldChange({
      field: "nonGoalsText",
      setSimpleDraftChecklist,
      setSimpleDirectiveDraftEdit,
      value,
    });
  };

  const handleScopeReviewedChange = (checked: boolean) => {
    handleSimpleDraftChecklistChange({
      checked,
      field: "scopeReviewed",
      setSimpleDraftChecklist,
    });
  };

  const handleVerificationReviewedChange = (checked: boolean) => {
    handleSimpleDraftChecklistChange({
      checked,
      field: "verificationReviewed",
      setSimpleDraftChecklist,
    });
  };

  const handleRegenerateSimpleDraft = () => {
    if (!directiveInstructionTrimmed) {
      return;
    }

    setSimpleDraftChecklist(EMPTY_SIMPLE_DRAFT_CHECKLIST);
    draftDirectiveMutation.mutate(directiveInstructionTrimmed);
  };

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
