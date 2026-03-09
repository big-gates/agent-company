import type {
  SimpleDirectiveDraftEditable,
  SimpleDraftChecklist,
} from "@/app/composition/dashboard/directive/dashboard-directive-hero-types";
import type { RuntimeDirectiveDraftResponse } from "@/features/runtime-control/model/runtime-types";

type SimpleDirectiveDraftField =
  | "goal"
  | "targetFilesText"
  | "verificationCommandsText"
  | "nonGoalsText";

export function buildSimpleDirectiveDraftEdit({
  joinSimpleDraftItems,
  response,
}: {
  joinSimpleDraftItems: (items: string[]) => string;
  response: RuntimeDirectiveDraftResponse;
}): SimpleDirectiveDraftEditable {
  return {
    goal: response.goal?.trim() || "",
    targetFilesText: joinSimpleDraftItems(response.targetFiles ?? []),
    verificationCommandsText: joinSimpleDraftItems(response.verificationCommands ?? []),
    nonGoalsText: joinSimpleDraftItems(response.nonGoals ?? []),
  };
}

export function isDashboardSimpleDraftReady({
  directiveInstructionTrimmed,
  isSimpleDirectiveMode,
  simpleDirectiveDraft,
  simpleDirectiveDraftEdit,
}: {
  directiveInstructionTrimmed: string;
  isSimpleDirectiveMode: boolean;
  simpleDirectiveDraft: RuntimeDirectiveDraftResponse | null;
  simpleDirectiveDraftEdit: SimpleDirectiveDraftEditable | null;
}) {
  return (
    isSimpleDirectiveMode &&
    !!simpleDirectiveDraft &&
    !!simpleDirectiveDraftEdit &&
    simpleDirectiveDraft.sourceInstruction.trim() === directiveInstructionTrimmed
  );
}

export function canSubmitDashboardSimpleDraft({
  hasSimpleDraftReady,
  simpleDraftChecklist,
}: {
  hasSimpleDraftReady: boolean;
  simpleDraftChecklist: SimpleDraftChecklist;
}) {
  return (
    hasSimpleDraftReady &&
    simpleDraftChecklist.scopeReviewed &&
    simpleDraftChecklist.verificationReviewed
  );
}

export function shouldResetDashboardSimpleDraft({
  nextInstruction,
  simpleDirectiveDraft,
}: {
  nextInstruction: string;
  simpleDirectiveDraft: RuntimeDirectiveDraftResponse | null;
}) {
  return (
    !!simpleDirectiveDraft &&
    simpleDirectiveDraft.sourceInstruction.trim() !== nextInstruction.trim()
  );
}

export function updateDashboardSimpleDraftEdit(
  previous: SimpleDirectiveDraftEditable | null,
  field: SimpleDirectiveDraftField,
  value: string,
) {
  return previous ? { ...previous, [field]: value } : previous;
}

export function updateDashboardSimpleDraftChecklist(
  previous: SimpleDraftChecklist,
  field: keyof SimpleDraftChecklist,
  checked: boolean,
) {
  return {
    ...previous,
    [field]: checked,
  };
}

export function isDashboardDirectiveSubmitDisabled({
  canSubmitSimpleDraft,
  draftDirectivePending,
  hasChiefTarget,
  hasSimpleDraftReady,
  isSimpleDirectiveMode,
  normalizedWorkdir,
  submitDirectivePending,
}: {
  canSubmitSimpleDraft: boolean;
  draftDirectivePending: boolean;
  hasChiefTarget: boolean;
  hasSimpleDraftReady: boolean;
  isSimpleDirectiveMode: boolean;
  normalizedWorkdir: string;
  submitDirectivePending: boolean;
}) {
  return (
    submitDirectivePending ||
    draftDirectivePending ||
    !normalizedWorkdir ||
    !hasChiefTarget ||
    (isSimpleDirectiveMode && hasSimpleDraftReady && !canSubmitSimpleDraft)
  );
}
