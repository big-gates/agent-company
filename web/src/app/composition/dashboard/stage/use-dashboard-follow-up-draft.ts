import { useCallback } from "react";

import { applyDashboardFollowUpDraft } from "@/app/composition/dashboard/stage/dashboard-stage-coordination-helpers";
import type { DashboardCompoundFollowUpSuggestion } from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-model";

export function useDashboardFollowUpDraft({
  compoundFollowUpSuggestion,
  setDirectiveInstruction,
  setDirectiveMessage,
}: {
  compoundFollowUpSuggestion: DashboardCompoundFollowUpSuggestion | null;
  setDirectiveInstruction: (directive: string) => void;
  setDirectiveMessage: (message: string) => void;
}) {
  return useCallback(() => {
    applyDashboardFollowUpDraft({
      directiveDraft: compoundFollowUpSuggestion?.directiveDraft,
      setDirectiveInstruction,
      setDirectiveMessage,
    });
  }, [compoundFollowUpSuggestion?.directiveDraft, setDirectiveInstruction, setDirectiveMessage]);
}
