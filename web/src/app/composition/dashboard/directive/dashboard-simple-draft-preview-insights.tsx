import type { SimpleDraftChecklist } from "@/app/composition/dashboard/directive/dashboard-directive-hero-types";
import type { RuntimeDirectiveDraftResponse } from "@/features/runtime-control/model/runtime-types";

interface DashboardSimpleDraftPreviewInsightsProps {
  canRegenerateSimpleDraft: boolean;
  onRegenerateSimpleDraft: () => void;
  onScopeReviewedChange: (checked: boolean) => void;
  onVerificationReviewedChange: (checked: boolean) => void;
  simpleDirectiveDraft: RuntimeDirectiveDraftResponse;
  simpleDraftChecklist: SimpleDraftChecklist;
}

function resolveCycleColor(estimatedCycles: number) {
  if (estimatedCycles <= 1) {
    return "#34d399";
  }

  if (estimatedCycles <= 2) {
    return "#fbbf24";
  }

  return "#f87171";
}

function resolveFailureRateColor(similarFailureRate: number) {
  if (similarFailureRate > 0.5) {
    return "#f87171";
  }

  if (similarFailureRate > 0.2) {
    return "#fbbf24";
  }

  return "#34d399";
}

export function DashboardSimpleDraftPreviewInsights({
  canRegenerateSimpleDraft,
  onRegenerateSimpleDraft,
  onScopeReviewedChange,
  onVerificationReviewedChange,
  simpleDirectiveDraft,
  simpleDraftChecklist,
}: DashboardSimpleDraftPreviewInsightsProps) {
  return (
    <>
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
                color: resolveCycleColor(simpleDirectiveDraft.estimatedCycles ?? 1),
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
                    color: resolveFailureRateColor(simpleDirectiveDraft.similarFailureRate),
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
    </>
  );
}
