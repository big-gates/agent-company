import type {
  RuntimeDirectiveDraftResponse,
  RuntimeRiskLevel,
} from "@/features/runtime-control/model/runtime-types";

import {
  DashboardDirectiveEditor,
  DashboardDirectiveFeedback,
  DashboardDirectiveModeToggle,
  DashboardDirectiveRuntimeControls,
  DashboardDirectiveSuggestion,
  DashboardSimpleDraftPreview,
  resolveDirectiveSubmitLabel,
} from "@/app/composition/dashboard/dashboard-directive-hero-sections";

export type DashboardDirectiveInputMode = "simple" | "advanced";

export interface SimpleDirectiveDraftEditable {
  goal: string;
  targetFilesText: string;
  verificationCommandsText: string;
  nonGoalsText: string;
}

export interface SimpleDraftChecklist {
  scopeReviewed: boolean;
  verificationReviewed: boolean;
}

export const EMPTY_SIMPLE_DRAFT_CHECKLIST: SimpleDraftChecklist = {
  scopeReviewed: false,
  verificationReviewed: false,
};

type DirectivePriority = "low" | "medium" | "high";

interface DashboardDirectiveHeroProps {
  hasChiefTarget: boolean;
  isSimpleDirectiveMode: boolean;
  directiveInstruction: string;
  directivePriority: DirectivePriority;
  directiveRiskLevel: RuntimeRiskLevel;
  nextDirectiveSuggestionText: string | null;
  onApplyNextDirectiveSuggestion: () => void;
  onSelectSimpleMode: () => void;
  onSelectAdvancedMode: () => void;
  onDirectiveInstructionChange: (value: string) => void;
  onDirectivePriorityChange: (value: DirectivePriority) => void;
  onDirectiveRiskLevelChange: (value: RuntimeRiskLevel) => void;
  onSubmit: () => void;
  simpleDirectiveDraft: RuntimeDirectiveDraftResponse | null;
  simpleDirectiveDraftEdit: SimpleDirectiveDraftEditable | null;
  simpleDraftChecklist: SimpleDraftChecklist;
  onSimpleDraftGoalChange: (value: string) => void;
  onSimpleDraftTargetFilesChange: (value: string) => void;
  onSimpleDraftVerificationCommandsChange: (value: string) => void;
  onSimpleDraftNonGoalsChange: (value: string) => void;
  onScopeReviewedChange: (checked: boolean) => void;
  onVerificationReviewedChange: (checked: boolean) => void;
  onRegenerateSimpleDraft: () => void;
  canRegenerateSimpleDraft: boolean;
  hasSimpleDraftReady: boolean;
  canSubmitSimpleDraft: boolean;
  isSubmitPending: boolean;
  isDraftPending: boolean;
  submitDisabled: boolean;
  directiveMessage: string;
  directiveComplexityWarning: string | null;
  activeExecutionMessage: string;
  showRuntimeControls: boolean;
  runtimePaused: boolean;
  isPauseRuntimePending: boolean;
  isResumeRuntimePending: boolean;
  onPauseRuntime: () => void;
  onResumeRuntime: () => void;
}

export function DashboardDirectiveHero({
  hasChiefTarget,
  isSimpleDirectiveMode,
  directiveInstruction,
  directivePriority,
  directiveRiskLevel,
  nextDirectiveSuggestionText,
  onApplyNextDirectiveSuggestion,
  onSelectSimpleMode,
  onSelectAdvancedMode,
  onDirectiveInstructionChange,
  onDirectivePriorityChange,
  onDirectiveRiskLevelChange,
  onSubmit,
  simpleDirectiveDraft,
  simpleDirectiveDraftEdit,
  simpleDraftChecklist,
  onSimpleDraftGoalChange,
  onSimpleDraftTargetFilesChange,
  onSimpleDraftVerificationCommandsChange,
  onSimpleDraftNonGoalsChange,
  onScopeReviewedChange,
  onVerificationReviewedChange,
  onRegenerateSimpleDraft,
  canRegenerateSimpleDraft,
  hasSimpleDraftReady,
  canSubmitSimpleDraft,
  isSubmitPending,
  isDraftPending,
  submitDisabled,
  directiveMessage,
  directiveComplexityWarning,
  activeExecutionMessage,
  showRuntimeControls,
  runtimePaused,
  isPauseRuntimePending,
  isResumeRuntimePending,
  onPauseRuntime,
  onResumeRuntime,
}: DashboardDirectiveHeroProps) {
  const submitLabel = resolveDirectiveSubmitLabel({
    hasSimpleDraftReady,
    inputMode: isSimpleDirectiveMode ? "simple" : "advanced",
    isDraftPending,
    isSubmitPending,
  });

  return (
    <form
      className="ceo-directive-hero"
      onSubmit={(event) => {
        event.preventDefault();
        onSubmit();
      }}
    >
      <DashboardDirectiveModeToggle
        isSimpleDirectiveMode={isSimpleDirectiveMode}
        onSelectAdvancedMode={onSelectAdvancedMode}
        onSelectSimpleMode={onSelectSimpleMode}
      />

      <DashboardDirectiveSuggestion
        nextDirectiveSuggestionText={nextDirectiveSuggestionText}
        onApplyNextDirectiveSuggestion={onApplyNextDirectiveSuggestion}
      />

      <DashboardDirectiveEditor
        directiveInstruction={directiveInstruction}
        directivePriority={directivePriority}
        directiveRiskLevel={directiveRiskLevel}
        isSimpleDirectiveMode={isSimpleDirectiveMode}
        onDirectiveInstructionChange={onDirectiveInstructionChange}
        onDirectivePriorityChange={onDirectivePriorityChange}
        onDirectiveRiskLevelChange={onDirectiveRiskLevelChange}
        submitDisabled={submitDisabled}
        submitLabel={submitLabel}
      />

      <DashboardSimpleDraftPreview
        canRegenerateSimpleDraft={canRegenerateSimpleDraft}
        canSubmitSimpleDraft={canSubmitSimpleDraft}
        hasSimpleDraftReady={hasSimpleDraftReady}
        onRegenerateSimpleDraft={onRegenerateSimpleDraft}
        onScopeReviewedChange={onScopeReviewedChange}
        onSimpleDraftGoalChange={onSimpleDraftGoalChange}
        onSimpleDraftNonGoalsChange={onSimpleDraftNonGoalsChange}
        onSimpleDraftTargetFilesChange={onSimpleDraftTargetFilesChange}
        onSimpleDraftVerificationCommandsChange={onSimpleDraftVerificationCommandsChange}
        onVerificationReviewedChange={onVerificationReviewedChange}
        simpleDirectiveDraft={simpleDirectiveDraft}
        simpleDirectiveDraftEdit={simpleDirectiveDraftEdit}
        simpleDraftChecklist={simpleDraftChecklist}
      />

      <DashboardDirectiveFeedback
        activeExecutionMessage={activeExecutionMessage}
        directiveComplexityWarning={directiveComplexityWarning}
        directiveMessage={directiveMessage}
        hasChiefTarget={hasChiefTarget}
      />

      <DashboardDirectiveRuntimeControls
        isPauseRuntimePending={isPauseRuntimePending}
        isResumeRuntimePending={isResumeRuntimePending}
        onPauseRuntime={onPauseRuntime}
        onResumeRuntime={onResumeRuntime}
        runtimePaused={runtimePaused}
        showRuntimeControls={showRuntimeControls}
      />
    </form>
  );
}
