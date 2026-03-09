import {
  DashboardDirectiveEditor,
  DashboardDirectiveFeedback,
  DashboardDirectiveRuntimeControls,
  DashboardDirectiveSuggestion,
  resolveDirectiveSubmitLabel,
} from "@/app/composition/dashboard/directive/dashboard-directive-hero-sections";
import type { DashboardDirectiveHeroProps } from "@/app/composition/dashboard/directive/dashboard-directive-hero-props";

export function DashboardDirectiveHero({
  hasChiefTarget,
  directiveInstruction,
  nextDirectiveSuggestionText,
  onApplyNextDirectiveSuggestion,
  onDirectiveInstructionChange,
  onSubmit,
  isSubmitPending,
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
      <DashboardDirectiveSuggestion
        nextDirectiveSuggestionText={nextDirectiveSuggestionText}
        onApplyNextDirectiveSuggestion={onApplyNextDirectiveSuggestion}
      />

      <DashboardDirectiveEditor
        directiveInstruction={directiveInstruction}
        onDirectiveInstructionChange={onDirectiveInstructionChange}
        submitDisabled={submitDisabled}
        submitLabel={submitLabel}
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
