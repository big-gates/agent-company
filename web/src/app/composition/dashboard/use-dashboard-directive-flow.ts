import { useState } from "react";
import type { QueryClient } from "@tanstack/react-query";

import {
  canSubmitDashboardSimpleDraft,
  isDashboardDirectiveSubmitDisabled,
  isDashboardSimpleDraftReady,
} from "@/app/composition/dashboard/dashboard-directive-flow-helpers";
import type { DirectivePriority } from "@/app/composition/dashboard/dashboard-directive-flow-types";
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
import type {
  RuntimeDirectiveDraftResponse,
  RuntimeOperatingMode,
  RuntimeRiskLevel,
} from "@/features/runtime-control/model/runtime-types";
import { useDashboardDirectiveActions } from "./use-dashboard-directive-actions";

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
