import type {
  RuntimeDirectiveDraftResponse,
} from "@/features/runtime-control/model/runtime-types";

import type {
  SimpleDirectiveDraftEditable,
  SimpleDraftChecklist,
} from "@/app/composition/dashboard/dashboard-directive-hero";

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
      <p className="ceo-feedback-meta">
        {simpleDirectiveDraft.previewSummary ??
          `예상 소요 ${simpleDirectiveDraft.estimatedMinutes ?? "-"}분 · 수정 범위 ${simpleDirectiveDraft.targetFiles.length}개 · 검증 명령 ${simpleDirectiveDraft.verificationCommands.length}개`}
      </p>
      {simpleDirectiveDraft.estimatedCycles != null && (
        <div
          style={{
            display: "flex",
            gap: "8px",
            alignItems: "center",
            padding: "5px 8px",
            borderRadius: "6px",
            background: "#0f172a",
            fontSize: "11px",
            color: "#94a3b8",
          }}
        >
          <span>🔍 유사 사례 {simpleDirectiveDraft.similarEpisodesCount}건</span>
          <span style={{ color: "#64748b" }}>·</span>
          <span>
            예상 사이클{" "}
            <span
              style={{
                fontWeight: 700,
                color:
                  (simpleDirectiveDraft.estimatedCycles ?? 1) <= 1
                    ? "#34d399"
                    : (simpleDirectiveDraft.estimatedCycles ?? 1) <= 2
                      ? "#fbbf24"
                      : "#f87171",
              }}
            >
              {simpleDirectiveDraft.estimatedCycles}회
            </span>
          </span>
          {simpleDirectiveDraft.similarFailureRate != null && (
            <>
              <span style={{ color: "#64748b" }}>·</span>
              <span>
                유사 사례 실패율{" "}
                <span
                  style={{
                    fontWeight: 600,
                    color:
                      simpleDirectiveDraft.similarFailureRate > 0.5
                        ? "#f87171"
                        : simpleDirectiveDraft.similarFailureRate > 0.2
                          ? "#fbbf24"
                          : "#34d399",
                  }}
                >
                  {(simpleDirectiveDraft.similarFailureRate * 100).toFixed(0)}%
                </span>
              </span>
            </>
          )}
        </div>
      )}
      <label
        className="ceo-simple-draft-label"
        style={{ display: "flex", gap: "8px", alignItems: "center" }}
      >
        <input
          type="checkbox"
          checked={simpleDraftChecklist.scopeReviewed}
          onChange={(event) => onScopeReviewedChange(event.target.checked)}
        />
        {(simpleDirectiveDraft.checklistItems && simpleDirectiveDraft.checklistItems[0]) ||
          "Scope(targetFiles) 경로를 확인했습니다."}
      </label>
      <label
        className="ceo-simple-draft-label"
        style={{ display: "flex", gap: "8px", alignItems: "center" }}
      >
        <input
          type="checkbox"
          checked={simpleDraftChecklist.verificationReviewed}
          onChange={(event) => onVerificationReviewedChange(event.target.checked)}
        />
        {(simpleDirectiveDraft.checklistItems && simpleDirectiveDraft.checklistItems[1]) ||
          "Verification commands를 실행 가능한 명령으로 확인했습니다."}
      </label>
      {simpleDirectiveDraft.notices && simpleDirectiveDraft.notices.length > 0 && (
        <p className="ceo-feedback-meta">자동 보강: {simpleDirectiveDraft.notices.join(" / ")}</p>
      )}
      <div className="ceo-simple-draft-actions">
        <button
          type="button"
          className="ceo-simple-draft-regen"
          onClick={onRegenerateSimpleDraft}
          disabled={!canRegenerateSimpleDraft}
        >
          초안 다시 생성
        </button>
      </div>
    </section>
  );
}
