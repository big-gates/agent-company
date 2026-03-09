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
