import type {
  RuntimeDirectiveDraftResponse,
} from "@/features/runtime-control/model/runtime-types";

import type {
  SimpleDirectiveDraftEditable,
  SimpleDraftChecklist,
} from "@/app/composition/dashboard/directive/dashboard-directive-hero-types";
import { DashboardSimpleDraftPreviewFields } from "@/app/composition/dashboard/directive/dashboard-simple-draft-preview-fields";
import { DashboardSimpleDraftPreviewInsights } from "@/app/composition/dashboard/directive/dashboard-simple-draft-preview-insights";

interface DashboardSimpleDraftPreviewProps {
  canRegenerateSimpleDraft: boolean;
  canSubmitSimpleDraft: boolean;
  hasSimpleDraftReady: boolean;
  onRegenerateSimpleDraft: () => void;
  onScopeReviewedChange: (checked: boolean) => void;
  onSimpleDraftGoalChange: (value: string) => void;
  onSimpleDraftNonGoalsChange: (value: string) => void;
  onSimpleDraftTargetFilesChange: (value: string) => void;
  onSimpleDraftVerificationCommandsChange: (value: string) => void;
  onVerificationReviewedChange: (checked: boolean) => void;
  simpleDirectiveDraft: RuntimeDirectiveDraftResponse | null;
  simpleDirectiveDraftEdit: SimpleDirectiveDraftEditable | null;
  simpleDraftChecklist: SimpleDraftChecklist;
}

export function DashboardSimpleDraftPreview({
  canRegenerateSimpleDraft,
  hasSimpleDraftReady,
  onRegenerateSimpleDraft,
  onScopeReviewedChange,
  onSimpleDraftGoalChange,
  onSimpleDraftNonGoalsChange,
  onSimpleDraftTargetFilesChange,
  onSimpleDraftVerificationCommandsChange,
  onVerificationReviewedChange,
  simpleDirectiveDraft,
  simpleDirectiveDraftEdit,
  simpleDraftChecklist,
}: DashboardSimpleDraftPreviewProps) {
  if (!hasSimpleDraftReady || !simpleDirectiveDraft || !simpleDirectiveDraftEdit) {
    return null;
  }

  return (
    <section className="ceo-simple-draft-preview">
      <p className="ceo-feedback-meta">자동 생성 초안 (수정 가능)</p>
      <DashboardSimpleDraftPreviewFields
        onSimpleDraftGoalChange={onSimpleDraftGoalChange}
        onSimpleDraftNonGoalsChange={onSimpleDraftNonGoalsChange}
        onSimpleDraftTargetFilesChange={onSimpleDraftTargetFilesChange}
        onSimpleDraftVerificationCommandsChange={onSimpleDraftVerificationCommandsChange}
        simpleDirectiveDraftEdit={simpleDirectiveDraftEdit}
      />
      <DashboardSimpleDraftPreviewInsights
        canRegenerateSimpleDraft={canRegenerateSimpleDraft}
        onRegenerateSimpleDraft={onRegenerateSimpleDraft}
        onScopeReviewedChange={onScopeReviewedChange}
        onVerificationReviewedChange={onVerificationReviewedChange}
        simpleDirectiveDraft={simpleDirectiveDraft}
        simpleDraftChecklist={simpleDraftChecklist}
      />
    </section>
  );
}
