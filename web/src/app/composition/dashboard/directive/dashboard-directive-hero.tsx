import {
  DashboardDirectiveEditor,
  DashboardDirectiveFeedback,
  DashboardDirectiveModeToggle,
  DashboardDirectiveRuntimeControls,
  DashboardDirectiveSuggestion,
  DashboardSimpleDraftPreview,
  resolveDirectiveSubmitLabel,
} from "@/app/composition/dashboard/directive/dashboard-directive-hero-sections";
import type { DashboardDirectiveHeroProps } from "@/app/composition/dashboard/directive/dashboard-directive-hero-props";

export * from "./dashboard-directive-hero-types";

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
