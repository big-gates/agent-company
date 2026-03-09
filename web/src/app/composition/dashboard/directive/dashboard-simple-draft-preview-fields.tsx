import type { SimpleDirectiveDraftEditable } from "@/app/composition/dashboard/directive/dashboard-directive-hero-types";

interface DashboardSimpleDraftPreviewFieldsProps {
  onSimpleDraftGoalChange: (value: string) => void;
  onSimpleDraftNonGoalsChange: (value: string) => void;
  onSimpleDraftTargetFilesChange: (value: string) => void;
  onSimpleDraftVerificationCommandsChange: (value: string) => void;
  simpleDirectiveDraftEdit: SimpleDirectiveDraftEditable;
}

export function DashboardSimpleDraftPreviewFields({
  onSimpleDraftGoalChange,
  onSimpleDraftNonGoalsChange,
  onSimpleDraftTargetFilesChange,
  onSimpleDraftVerificationCommandsChange,
  simpleDirectiveDraftEdit,
}: DashboardSimpleDraftPreviewFieldsProps) {
  return (
    <>
      <label className="ceo-simple-draft-label" htmlFor="ceo-simple-goal">
        Goal
      </label>
      <input
        id="ceo-simple-goal"
        className="ceo-simple-draft-input"
        value={simpleDirectiveDraftEdit.goal}
        onChange={(event) => onSimpleDraftGoalChange(event.target.value)}
        placeholder="이번 지시의 핵심 목표"
      />
      <label className="ceo-simple-draft-label" htmlFor="ceo-simple-scope">
        Scope (한 줄 1개)
      </label>
      <textarea
        id="ceo-simple-scope"
        className="ceo-simple-draft-textarea"
        rows={3}
        value={simpleDirectiveDraftEdit.targetFilesText}
        onChange={(event) => onSimpleDraftTargetFilesChange(event.target.value)}
      />
      <label className="ceo-simple-draft-label" htmlFor="ceo-simple-verify">
        Verification Commands (한 줄 1개)
      </label>
      <textarea
        id="ceo-simple-verify"
        className="ceo-simple-draft-textarea"
        rows={3}
        value={simpleDirectiveDraftEdit.verificationCommandsText}
        onChange={(event) => onSimpleDraftVerificationCommandsChange(event.target.value)}
      />
      <label className="ceo-simple-draft-label" htmlFor="ceo-simple-non-goals">
        Non-Goals (한 줄 1개)
      </label>
      <textarea
        id="ceo-simple-non-goals"
        className="ceo-simple-draft-textarea"
        rows={3}
        value={simpleDirectiveDraftEdit.nonGoalsText}
        onChange={(event) => onSimpleDraftNonGoalsChange(event.target.value)}
      />
    </>
  );
}
