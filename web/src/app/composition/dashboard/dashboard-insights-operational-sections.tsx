import type {
  RuntimeMemberScorePolicyApplyResponse,
  RuntimeMemberScorePolicyApproveResponse,
  RuntimeMemberScorePolicyPreviewResponse,
  RuntimeMemberScorePolicyRollbackResponse,
  RuntimeMemberScoreTuningSummary,
  RuntimeMetricsResponse,
} from "@/features/runtime-control/model/runtime-types";

interface DashboardInsightsKpiRowProps {
  completedTaskCount: number;
  contextWarnings: RuntimeMetricsResponse["contextWarnings"];
  inboxCount: number;
  inProgressTaskCount: number;
}

interface DashboardInsightsMetricsSectionProps {
  contextWarnings: RuntimeMetricsResponse["contextWarnings"];
  stageInputTokenSummaries: RuntimeMetricsResponse["stageInputTokens"];
  stageTokenCalibrationSummaries: RuntimeMetricsResponse["stageTokenCalibration"];
}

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

export function DashboardInsightsKpiRow({
  completedTaskCount,
  contextWarnings,
  inboxCount,
  inProgressTaskCount,
}: DashboardInsightsKpiRowProps) {
  return (
    <div className="ceo-kpi-row">
      <div className="ceo-kpi-item">
        <span>진행 중</span>
        <strong style={{ color: inProgressTaskCount > 0 ? "#38bdf8" : "#94a3b8" }}>
          {inProgressTaskCount}
        </strong>
      </div>
      <div className="ceo-kpi-divider" />
      <div className="ceo-kpi-item">
        <span>승인 대기</span>
        <strong style={{ color: inboxCount > 0 ? "#fb923c" : "#94a3b8" }}>
          {inboxCount}
        </strong>
      </div>
      <div className="ceo-kpi-divider" />
      <div className="ceo-kpi-item">
        <span>완료</span>
        <strong style={{ color: completedTaskCount > 0 ? "#4ade80" : "#94a3b8" }}>
          {completedTaskCount}
        </strong>
      </div>
      <div className="ceo-kpi-divider" />
      <div className="ceo-kpi-item">
        <span>컨텍스트 경고</span>
        <strong style={{ color: contextWarnings.length > 0 ? "#f59e0b" : "#94a3b8" }}>
          {contextWarnings.length}
        </strong>
      </div>
    </div>
  );
}

export function DashboardInsightsMetricsSection({
  contextWarnings,
  stageInputTokenSummaries,
  stageTokenCalibrationSummaries,
}: DashboardInsightsMetricsSectionProps) {
  const latestContextWarning = contextWarnings[0];

  return (
    <>
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          marginBottom: "8px",
        }}
      >
        <strong style={{ fontSize: "12px", color: "#e2e8f0" }}>
          Stage Input Tokens (p50/p95)
        </strong>
        <span style={{ fontSize: "11px", color: "#94a3b8" }}>
          {stageInputTokenSummaries.length > 0
            ? `samples=${stageInputTokenSummaries.reduce((sum, item) => sum + item.samples, 0)}`
            : "수집 대기"}
        </span>
      </div>
      {stageInputTokenSummaries.length === 0 ? (
        <p className="ceo-feedback-meta" style={{ margin: 0 }}>
          자동 실행 후 metrics에서 stage별 입력 토큰이 집계됩니다.
        </p>
      ) : (
        <div style={{ display: "flex", flexWrap: "wrap", gap: "8px" }}>
          {stageInputTokenSummaries.map((item) => (
            <article
              key={item.stage}
              style={{
                minWidth: "140px",
                flex: "1 1 140px",
                borderRadius: "10px",
                border: "1px solid rgba(148, 163, 184, 0.18)",
                background: "rgba(15, 23, 42, 0.5)",
                padding: "8px 10px",
              }}
            >
              <div style={{ fontSize: "11px", color: "#94a3b8" }}>{item.stage}</div>
              <div style={{ fontSize: "14px", color: "#38bdf8", fontWeight: 700 }}>
                {item.p50InputTokens}/{item.p95InputTokens}
              </div>
              <div style={{ fontSize: "10px", color: "#a5b4fc" }}>
                n={item.samples}, latest={item.latestInputTokens}
              </div>
            </article>
          ))}
        </div>
      )}
      {contextWarnings.length > 0 && (
        <div
          style={{
            marginTop: "10px",
            padding: "10px 12px",
            borderRadius: "10px",
            border: "1px solid rgba(245, 158, 11, 0.38)",
            background: "rgba(120, 53, 15, 0.22)",
          }}
        >
          <div style={{ fontSize: "12px", color: "#fbbf24", fontWeight: 700 }}>
            Context Degraded Warning
          </div>
          <div style={{ fontSize: "11px", color: "#fde68a", marginTop: "4px" }}>
            최근 경고 {contextWarnings.length}건
            {latestContextWarning
              ? ` · stage=${latestContextWarning.stage || "unknown"} · agent=${latestContextWarning.agent || "unknown"}`
              : ""}
          </div>
          {latestContextWarning && latestContextWarning.reasons.length > 0 && (
            <ul
              style={{
                margin: "8px 0 0",
                paddingLeft: "18px",
                color: "#fde68a",
                fontSize: "11px",
              }}
            >
              {latestContextWarning.reasons.slice(0, 3).map((reason, index) => (
                <li key={`context-warning-reason-${index}`}>{reason}</li>
              ))}
            </ul>
          )}
        </div>
      )}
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
            Stage Token Calibration (scale p50/p95/latest)
          </strong>
          <span style={{ fontSize: "11px", color: "#94a3b8" }}>
            {stageTokenCalibrationSummaries.length > 0
              ? `samples=${stageTokenCalibrationSummaries.reduce((sum, item) => sum + item.samples, 0)}`
              : "수집 대기"}
          </span>
        </div>
        {stageTokenCalibrationSummaries.length === 0 ? (
          <p className="ceo-feedback-meta" style={{ margin: 0 }}>
            provider usage 토큰이 수집되면 stage별 보정 계수(p50/p95/latest)가 표시됩니다.
          </p>
        ) : (
          <div style={{ display: "flex", flexWrap: "wrap", gap: "8px" }}>
            {stageTokenCalibrationSummaries.map((item) => (
              <article
                key={`calibration-${item.stage}`}
                style={{
                  minWidth: "180px",
                  flex: "1 1 180px",
                  borderRadius: "10px",
                  border: "1px solid rgba(148, 163, 184, 0.18)",
                  background: "rgba(15, 23, 42, 0.5)",
                  padding: "8px 10px",
                }}
              >
                <div style={{ fontSize: "11px", color: "#94a3b8" }}>{item.stage}</div>
                <div style={{ fontSize: "14px", color: "#22d3ee", fontWeight: 700 }}>
                  {item.p50Scale.toFixed(2)}/{item.p95Scale.toFixed(2)}/
                  {item.latestScale.toFixed(2)}
                </div>
                <div style={{ fontSize: "10px", color: "#a5b4fc" }}>
                  n={item.samples}, avg|err|={item.avgAbsErrorTokens.toFixed(1)}
                </div>
              </article>
            ))}
          </div>
        )}
      </div>
    </>
  );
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
