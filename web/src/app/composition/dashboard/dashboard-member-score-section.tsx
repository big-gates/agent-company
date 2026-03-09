import type {
  RuntimeMemberScorePolicyApplyResponse,
  RuntimeMemberScorePolicyApproveResponse,
  RuntimeMemberScorePolicyPreviewResponse,
  RuntimeMemberScorePolicyRollbackResponse,
  RuntimeMemberScoreTuningSummary,
} from "@/features/runtime-control/model/runtime-types";

interface DashboardMemberScoreSectionProps {
  canApplyMemberScorePolicy: boolean;
  canApproveMemberScorePolicy: boolean;
  canPreviewMemberScorePolicy: boolean;
  canRollbackMemberScorePolicy: boolean;
  isApplyMemberScorePolicyPending: boolean;
  isApproveMemberScorePolicyPending: boolean;
  isPreviewMemberScorePolicyPending: boolean;
  isRollbackMemberScorePolicyPending: boolean;
  memberScorePolicyApplyResult: RuntimeMemberScorePolicyApplyResponse | null;
  memberScorePolicyApproveResult: RuntimeMemberScorePolicyApproveResponse | null;
  memberScorePolicyPreviewResult: RuntimeMemberScorePolicyPreviewResponse | null;
  memberScorePolicyRollbackResult: RuntimeMemberScorePolicyRollbackResponse | null;
  memberScoreRecommendationDistance: number | null;
  memberScoreTuning?: RuntimeMemberScoreTuningSummary;
  onApplyMemberScorePolicy: () => void;
  onApproveMemberScorePolicy: () => void;
  onPreviewMemberScorePolicy: () => void;
  onRollbackMemberScorePolicy: () => void;
}

export function DashboardMemberScoreSection({
  canApplyMemberScorePolicy,
  canApproveMemberScorePolicy,
  canPreviewMemberScorePolicy,
  canRollbackMemberScorePolicy,
  isApplyMemberScorePolicyPending,
  isApproveMemberScorePolicyPending,
  isPreviewMemberScorePolicyPending,
  isRollbackMemberScorePolicyPending,
  memberScorePolicyApplyResult,
  memberScorePolicyApproveResult,
  memberScorePolicyPreviewResult,
  memberScorePolicyRollbackResult,
  memberScoreRecommendationDistance,
  memberScoreTuning,
  onApplyMemberScorePolicy,
  onApproveMemberScorePolicy,
  onPreviewMemberScorePolicy,
  onRollbackMemberScorePolicy,
}: DashboardMemberScoreSectionProps) {
  return (
    <div
      style={{
        marginTop: "10px",
        paddingTop: "10px",
        borderTop: "1px solid rgba(148, 163, 184, 0.18)",
      }}
    >
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          marginBottom: "8px",
        }}
      >
        <strong style={{ fontSize: "12px", color: "#e2e8f0" }}>
          Member Score Auto-Tuning
        </strong>
        <div style={{ display: "flex", alignItems: "center", gap: "6px", flexWrap: "wrap" }}>
          <span style={{ fontSize: "11px", color: "#94a3b8" }}>
            {memberScoreTuning
              ? `samples=${memberScoreTuning.sampleCount} · confidence=${memberScoreTuning.confidence}`
              : "수집 대기"}
          </span>
          {memberScoreTuning && (
            <>
              <button
                type="button"
                className="ceo-compound-suggest-btn"
                disabled={!canPreviewMemberScorePolicy || isPreviewMemberScorePolicyPending}
                onClick={onPreviewMemberScorePolicy}
              >
                {isPreviewMemberScorePolicyPending ? "드라이런 중..." : "드라이런"}
              </button>
              <button
                type="button"
                className="ceo-compound-suggest-btn"
                disabled={!canApproveMemberScorePolicy || isApproveMemberScorePolicyPending}
                onClick={onApproveMemberScorePolicy}
              >
                {isApproveMemberScorePolicyPending ? "승인 중..." : "승인"}
              </button>
              <button
                type="button"
                className="ceo-compound-suggest-btn"
                disabled={!canApplyMemberScorePolicy || isApplyMemberScorePolicyPending}
                onClick={onApplyMemberScorePolicy}
              >
                {isApplyMemberScorePolicyPending ? "적용 중..." : "적용"}
              </button>
              <button
                type="button"
                className="ceo-compound-suggest-btn"
                disabled={!canRollbackMemberScorePolicy || isRollbackMemberScorePolicyPending}
                onClick={onRollbackMemberScorePolicy}
              >
                {isRollbackMemberScorePolicyPending ? "롤백 중..." : "롤백"}
              </button>
            </>
          )}
        </div>
      </div>
      {!memberScoreTuning ? (
        <p className="ceo-feedback-meta" style={{ margin: 0 }}>
          WORK 성공/차단 메트릭이 쌓이면 member scoring 가중치 추천이 표시됩니다.
        </p>
      ) : (
        <div style={{ display: "grid", gap: "6px" }}>
          <p className="ceo-feedback-meta" style={{ margin: 0 }}>
            blockedRate={memberScoreTuning.blockedRate.toFixed(2)} · accuracy=
            {memberScoreTuning.avgFileAccuracy.toFixed(2)} · reworkRate=
            {memberScoreTuning.reworkRate.toFixed(2)}
          </p>
          <p style={{ margin: 0, fontSize: "11px", color: "#cbd5e1" }}>
            {memberScoreTuning.recommendationReason}
          </p>
          <p style={{ margin: 0, fontSize: "11px", color: "#93c5fd" }}>
            recommended: backendMatch={memberScoreTuning.recommended.backendMatchBonus}, ragMatch=
            {memberScoreTuning.recommended.ragMatchBonus}, frontendMatch=
            {memberScoreTuning.recommended.frontendMatchBonus}, qualityMatch=
            {memberScoreTuning.recommended.qualityMatchBonus}, highRisk=
            {memberScoreTuning.recommended.highRiskBonus}
          </p>
          <p style={{ margin: 0, fontSize: "11px", color: "#a5b4fc" }}>
            current Δ(recommended)={memberScoreRecommendationDistance}
          </p>
          {memberScorePolicyPreviewResult && (
            <p style={{ margin: 0, fontSize: "11px", color: "#67e8f9" }}>
              last preview Δ: {memberScorePolicyPreviewResult.recommendationDistanceBefore} →
              {memberScorePolicyPreviewResult.recommendationDistanceAfter}
            </p>
          )}
          {memberScorePolicyApproveResult && (
            <p style={{ margin: 0, fontSize: "11px", color: "#7dd3fc" }}>
              approvalId={memberScorePolicyApproveResult.approvalId} (exp{" "}
              {memberScorePolicyApproveResult.approvalExpiresAt})
            </p>
          )}
          {memberScorePolicyApplyResult && (
            <p style={{ margin: 0, fontSize: "11px", color: "#22d3ee" }}>
              last apply Δ: {memberScorePolicyApplyResult.recommendationDistanceBefore} →
              {memberScorePolicyApplyResult.recommendationDistanceAfter}
            </p>
          )}
          {memberScorePolicyRollbackResult && (
            <p style={{ margin: 0, fontSize: "11px", color: "#5eead4" }}>
              last rollback Δ: {memberScorePolicyRollbackResult.recommendationDistanceBefore} →
              {memberScorePolicyRollbackResult.recommendationDistanceAfter}
            </p>
          )}
        </div>
      )}
    </div>
  );
}
