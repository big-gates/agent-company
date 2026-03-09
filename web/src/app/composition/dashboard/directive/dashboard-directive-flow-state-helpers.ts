import type { Dispatch, SetStateAction } from "react";

import {
  EMPTY_SIMPLE_DRAFT_CHECKLIST,
  type SimpleDirectiveDraftEditable,
  type SimpleDraftChecklist,
} from "@/app/composition/dashboard/directive/dashboard-directive-hero-types";
import {
  shouldResetDashboardSimpleDraft,
  updateDashboardSimpleDraftChecklist,
  updateDashboardSimpleDraftEdit,
} from "@/app/composition/dashboard/directive/dashboard-directive-flow-helpers";
import type { RuntimeDirectiveDraftResponse } from "@/features/runtime-control/model/runtime-types";

type ResetSimpleDirectiveDraftState = () => void;
type SetSimpleDraftChecklist = Dispatch<SetStateAction<SimpleDraftChecklist>>;
type SetSimpleDirectiveDraftEdit = Dispatch<SetStateAction<SimpleDirectiveDraftEditable | null>>;

export function handleDirectiveInstructionInputChange({
  nextInstruction,
  resetSimpleDirectiveDraftState,
  setDirectiveInstruction,
  simpleDirectiveDraft,
}: {
  nextInstruction: string;
  resetSimpleDirectiveDraftState: ResetSimpleDirectiveDraftState;
  setDirectiveInstruction: (value: string) => void;
  simpleDirectiveDraft: RuntimeDirectiveDraftResponse | null;
}) {
  setDirectiveInstruction(nextInstruction);
  if (shouldResetDashboardSimpleDraft({ nextInstruction, simpleDirectiveDraft })) {
    resetSimpleDirectiveDraftState();
  }
}

export function handleDirectiveModeInputChange({
  mode,
  resetSimpleDirectiveDraftState,
  setDirectiveInputMode,
}: {
  mode: "simple" | "advanced";
  resetSimpleDirectiveDraftState: ResetSimpleDirectiveDraftState;
  setDirectiveInputMode: (value: "simple" | "advanced") => void;
}) {
  setDirectiveInputMode(mode);
  resetSimpleDirectiveDraftState();
}

export function handleSimpleDraftFieldChange({
  field,
  setSimpleDraftChecklist,
  setSimpleDirectiveDraftEdit,
  value,
}: {
  field: keyof SimpleDirectiveDraftEditable;
  setSimpleDraftChecklist: SetSimpleDraftChecklist;
  setSimpleDirectiveDraftEdit: SetSimpleDirectiveDraftEdit;
  value: string;
}) {
  setSimpleDraftChecklist(EMPTY_SIMPLE_DRAFT_CHECKLIST);
  setSimpleDirectiveDraftEdit((previous) =>
    updateDashboardSimpleDraftEdit(previous, field, value),
  );
}

export function handleSimpleDraftChecklistChange({
  checked,
  field,
  setSimpleDraftChecklist,
}: {
  checked: boolean;
  field: keyof SimpleDraftChecklist;
  setSimpleDraftChecklist: SetSimpleDraftChecklist;
}) {
  setSimpleDraftChecklist((previous) => ({
    ...updateDashboardSimpleDraftChecklist(previous, field, checked),
  }));
}
