import type {
  RuntimeDirectiveDraftResponse,
  RuntimeRiskLevel,
} from "@/features/runtime-control/model/runtime-types";

import type { DirectivePriority } from "@/app/composition/dashboard/directive/dashboard-directive-flow-types";
import type {
  SimpleDirectiveDraftEditable,
  SimpleDraftChecklist,
} from "@/app/composition/dashboard/directive/dashboard-directive-hero-types";

export interface DashboardDirectiveHeroProps {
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
