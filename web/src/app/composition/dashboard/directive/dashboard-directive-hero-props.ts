export interface DashboardDirectiveHeroProps {
  hasChiefTarget: boolean;
  directiveInstruction: string;
  nextDirectiveSuggestionText: string | null;
  onApplyNextDirectiveSuggestion: () => void;
  onDirectiveInstructionChange: (value: string) => void;
  onSubmit: () => void;
  isSubmitPending: boolean;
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
