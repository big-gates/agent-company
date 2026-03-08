import type {
  AgentExperienceSummary,
  AgentHeatmap,
  CycleCompletion,
  DirectiveHistory,
  EpisodeDayItem,
  ExperienceStats,
  ExperienceTimeline,
  RuntimeMemberScorePolicyApplyResponse,
  RuntimeMemberScorePolicyApproveResponse,
  RuntimeMemberScorePolicyPreviewResponse,
  RuntimeMemberScorePolicyRollbackResponse,
  RuntimeMemberScoreTuningSummary,
  RuntimeMetricsResponse,
} from "@/features/runtime-control/model/runtime-types";

interface DashboardInsightsPanelProps {
  inProgressTaskCount: number;
  inboxCount: number;
  completedTaskCount: number;
  stageInputTokenSummaries: RuntimeMetricsResponse["stageInputTokens"];
  stageTokenCalibrationSummaries: RuntimeMetricsResponse["stageTokenCalibration"];
  contextWarnings: RuntimeMetricsResponse["contextWarnings"];
  memberScoreTuning?: RuntimeMemberScoreTuningSummary;
  memberScoreRecommendationDistance: number | null;
  canPreviewMemberScorePolicy: boolean;
  isPreviewMemberScorePolicyPending: boolean;
  onPreviewMemberScorePolicy: () => void;
  canApproveMemberScorePolicy: boolean;
  isApproveMemberScorePolicyPending: boolean;
  onApproveMemberScorePolicy: () => void;
  canApplyMemberScorePolicy: boolean;
  isApplyMemberScorePolicyPending: boolean;
  onApplyMemberScorePolicy: () => void;
  canRollbackMemberScorePolicy: boolean;
  isRollbackMemberScorePolicyPending: boolean;
  onRollbackMemberScorePolicy: () => void;
  memberScorePolicyPreviewResult: RuntimeMemberScorePolicyPreviewResponse | null;
  memberScorePolicyApproveResult: RuntimeMemberScorePolicyApproveResponse | null;
  memberScorePolicyApplyResult: RuntimeMemberScorePolicyApplyResponse | null;
  memberScorePolicyRollbackResult: RuntimeMemberScorePolicyRollbackResponse | null;
  experienceStats?: ExperienceStats;
  agentHeatmap?: AgentHeatmap;
  cycleCompletion?: CycleCompletion;
  directiveHistory?: DirectiveHistory;
  experienceTimeline?: ExperienceTimeline;
}

export function DashboardInsightsPanel({
  inProgressTaskCount,
  inboxCount,
  completedTaskCount,
  stageInputTokenSummaries,
  stageTokenCalibrationSummaries,
  contextWarnings,
  memberScoreTuning,
  memberScoreRecommendationDistance,
  canPreviewMemberScorePolicy,
  isPreviewMemberScorePolicyPending,
  onPreviewMemberScorePolicy,
  canApproveMemberScorePolicy,
  isApproveMemberScorePolicyPending,
  onApproveMemberScorePolicy,
  canApplyMemberScorePolicy,
  isApplyMemberScorePolicyPending,
  onApplyMemberScorePolicy,
  canRollbackMemberScorePolicy,
  isRollbackMemberScorePolicyPending,
  onRollbackMemberScorePolicy,
  memberScorePolicyPreviewResult,
  memberScorePolicyApproveResult,
  memberScorePolicyApplyResult,
  memberScorePolicyRollbackResult,
  experienceStats,
  agentHeatmap,
  cycleCompletion,
  directiveHistory,
  experienceTimeline,
}: DashboardInsightsPanelProps) {
  const latestContextWarning = contextWarnings[0];

  return (
    <>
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

      <section
        style={{
          marginTop: "10px",
          padding: "10px 12px",
          borderRadius: "12px",
          border: "1px solid rgba(148, 163, 184, 0.28)",
          background: "rgba(15, 23, 42, 0.35)",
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
              <ul style={{ margin: "8px 0 0", paddingLeft: "18px", color: "#fde68a", fontSize: "11px" }}>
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
                    {item.p50Scale.toFixed(2)}/{item.p95Scale.toFixed(2)}/{item.latestScale.toFixed(2)}
                  </div>
                  <div style={{ fontSize: "10px", color: "#a5b4fc" }}>
                    n={item.samples}, avg|err|={item.avgAbsErrorTokens.toFixed(1)}
                  </div>
                </article>
              ))}
            </div>
          )}
        </div>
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
              Experience Analytics
            </strong>
            <span style={{ fontSize: "11px", color: "#94a3b8" }}>
              {experienceStats
                ? `총 ${experienceStats.totalEpisodes}개 에피소드`
                : "수집 대기"}
            </span>
          </div>
          {!experienceStats || experienceStats.totalEpisodes === 0 ? (
            <p className="ceo-feedback-meta" style={{ margin: 0 }}>
              사이클 완료 후 경험 데이터가 쌓이면 통계가 표시됩니다.
            </p>
          ) : (
            <div style={{ display: "grid", gap: "8px" }}>
              {experienceStats.consecutiveFailures >= 3 && (
                <div
                  style={{
                    borderRadius: "8px",
                    border: "1px solid rgba(248, 113, 113, 0.4)",
                    background: "rgba(127, 29, 29, 0.3)",
                    padding: "8px 12px",
                    display: "flex",
                    alignItems: "flex-start",
                    gap: "8px",
                  }}
                >
                  <span style={{ fontSize: "14px", flexShrink: 0 }}>⚠️</span>
                  <div>
                    <div style={{ fontSize: "12px", color: "#fca5a5", fontWeight: 600 }}>
                      연속 {experienceStats.consecutiveFailures}회 실패
                    </div>
                    <div style={{ fontSize: "11px", color: "#fca5a5", opacity: 0.85 }}>
                      {experienceStats.mostFrequentFailureKind
                        ? `주요 실패 유형: ${experienceStats.mostFrequentFailureKind} — PLAN 단계에서 개선 방향을 검토하세요.`
                        : "PLAN 단계에서 개선 방향을 검토하세요."}
                    </div>
                  </div>
                </div>
              )}
              <div style={{ display: "flex", gap: "8px", flexWrap: "wrap" }}>
                <article
                  style={{
                    minWidth: "120px",
                    flex: "1 1 120px",
                    borderRadius: "10px",
                    border: "1px solid rgba(148, 163, 184, 0.18)",
                    background: "rgba(15, 23, 42, 0.5)",
                    padding: "8px 10px",
                  }}
                >
                  <div style={{ fontSize: "11px", color: "#94a3b8" }}>평균 파일 정확도</div>
                  <div style={{ fontSize: "14px", color: "#34d399", fontWeight: 700 }}>
                    {experienceStats.avgFileAccuracy != null
                      ? `${(experienceStats.avgFileAccuracy * 100).toFixed(1)}%`
                      : "—"}
                  </div>
                </article>
                {experienceStats.avgReviewCompletionPct != null && (
                  <article
                    style={{
                      minWidth: "120px",
                      flex: "1 1 120px",
                      borderRadius: "10px",
                      border: "1px solid rgba(148, 163, 184, 0.18)",
                      background: "rgba(15, 23, 42, 0.5)",
                      padding: "8px 10px",
                    }}
                  >
                    <div style={{ fontSize: "11px", color: "#94a3b8" }}>평균 REVIEW 달성률</div>
                    <div
                      style={{
                        fontSize: "14px",
                        fontWeight: 700,
                        color:
                          experienceStats.avgReviewCompletionPct >= 80
                            ? "#34d399"
                            : experienceStats.avgReviewCompletionPct >= 50
                              ? "#fbbf24"
                              : "#f87171",
                      }}
                    >
                      {experienceStats.avgReviewCompletionPct.toFixed(1)}%
                    </div>
                  </article>
                )}
                <article
                  style={{
                    minWidth: "140px",
                    flex: "1 1 140px",
                    borderRadius: "10px",
                    border: "1px solid rgba(148, 163, 184, 0.18)",
                    background: "rgba(15, 23, 42, 0.5)",
                    padding: "8px 10px",
                  }}
                >
                  <div style={{ fontSize: "11px", color: "#94a3b8", marginBottom: "4px" }}>
                    성공률 트렌드
                  </div>
                  <div style={{ display: "flex", alignItems: "baseline", gap: "6px" }}>
                    <span style={{ fontSize: "14px", fontWeight: 700, color: "#e2e8f0" }}>
                      {(experienceStats.successRateAll * 100).toFixed(0)}%
                    </span>
                    <span style={{ fontSize: "10px", color: "#64748b" }}>전체</span>
                    {experienceStats.successRate7d != null && (() => {
                      const diff = experienceStats.successRate7d - experienceStats.successRateAll;
                      const improving = diff > 0.05;
                      const degrading = diff < -0.05;
                      const arrow = improving ? "↑" : degrading ? "↓" : "→";
                      const color = improving ? "#34d399" : degrading ? "#f87171" : "#94a3b8";
                      return (
                        <span style={{ fontSize: "12px", fontWeight: 600, color }}>
                          {arrow} {(experienceStats.successRate7d * 100).toFixed(0)}%
                          <span style={{ fontSize: "10px", fontWeight: 400, color: "#64748b" }}> 7d</span>
                        </span>
                      );
                    })()}
                  </div>
                  <div style={{ fontSize: "10px", color: "#64748b", marginTop: "2px" }}>
                    실패 {experienceStats.totalFailures}건 / 총 {experienceStats.totalEpisodes}건
                  </div>
                </article>
                <article
                  style={{
                    minWidth: "160px",
                    flex: "2 1 160px",
                    borderRadius: "10px",
                    border: "1px solid rgba(148, 163, 184, 0.18)",
                    background: "rgba(15, 23, 42, 0.5)",
                    padding: "8px 10px",
                  }}
                >
                  <div style={{ fontSize: "11px", color: "#94a3b8", marginBottom: "4px" }}>
                    최근 정확도 트렌드
                  </div>
                  <div style={{ display: "flex", gap: "3px", alignItems: "flex-end", height: "24px" }}>
                    {experienceStats.recentAccuracyTrend.length === 0 ? (
                      <span style={{ fontSize: "11px", color: "#64748b" }}>데이터 없음</span>
                    ) : (
                      experienceStats.recentAccuracyTrend.map((value, index) => (
                        <div
                          key={`trend-${index}`}
                          title={`${(value * 100).toFixed(1)}%`}
                          style={{
                            width: "10px",
                            height: `${Math.max(4, Math.round(value * 24))}px`,
                            borderRadius: "2px",
                            background:
                              value >= 0.8
                                ? "#34d399"
                                : value >= 0.5
                                  ? "#fbbf24"
                                  : "#f87171",
                          }}
                        />
                      ))
                    )}
                  </div>
                </article>
              </div>
              {experienceStats.topInsights.length > 0 && (
                <div
                  style={{
                    borderRadius: "10px",
                    border: "1px solid rgba(148, 163, 184, 0.18)",
                    background: "rgba(15, 23, 42, 0.5)",
                    padding: "8px 10px",
                  }}
                >
                  <div style={{ fontSize: "11px", color: "#94a3b8", marginBottom: "4px" }}>
                    자주 등장하는 교훈 (Top {experienceStats.topInsights.length})
                  </div>
                  <ul style={{ margin: 0, paddingLeft: "16px", color: "#a5b4fc", fontSize: "11px" }}>
                    {experienceStats.topInsights.map((insight, index) => (
                      <li key={`insight-${index}`} style={{ marginBottom: "2px" }}>{insight}</li>
                    ))}
                  </ul>
                </div>
              )}
              <div
                style={{
                  borderRadius: "10px",
                  border: "1px solid rgba(148, 163, 184, 0.18)",
                  background: "rgba(15, 23, 42, 0.5)",
                  padding: "8px 10px",
                }}
              >
                <div style={{ fontSize: "11px", color: "#94a3b8", marginBottom: "6px" }}>
                  최근 에피소드
                </div>
                <div style={{ display: "grid", gap: "4px" }}>
                  {experienceStats.recentEpisodes.slice(0, 5).map((episode) => (
                    <div
                      key={episode.workId}
                      style={{
                        display: "flex",
                        justifyContent: "space-between",
                        alignItems: "center",
                        fontSize: "11px",
                        color: "#cbd5e1",
                      }}
                    >
                      <span
                        style={{
                          overflow: "hidden",
                          textOverflow: "ellipsis",
                          whiteSpace: "nowrap",
                          maxWidth: "160px",
                        }}
                        title={episode.taskTitle}
                      >
                        {episode.taskTitle}
                      </span>
                      <div style={{ display: "flex", gap: "6px", flexShrink: 0 }}>
                        {episode.fileAccuracy != null && (
                          <span
                            style={{
                              color:
                                episode.fileAccuracy >= 0.8
                                  ? "#34d399"
                                  : episode.fileAccuracy >= 0.5
                                    ? "#fbbf24"
                                    : "#f87171",
                            }}
                          >
                            {(episode.fileAccuracy * 100).toFixed(0)}%
                          </span>
                        )}
                        {episode.insightsCount > 0 && (
                          <span style={{ color: "#a5b4fc" }}>{episode.insightsCount}교훈</span>
                        )}
                      </div>
                    </div>
                  ))}
                </div>
              </div>
              {experienceStats.healthScore !== undefined && (
                <article
                  style={{
                    borderRadius: "10px",
                    background: "#0f172a",
                    padding: "10px 12px",
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "space-between",
                    gap: "12px",
                  }}
                >
                  <div>
                    <div style={{ fontSize: "11px", color: "#94a3b8" }}>경험 건강 점수</div>
                    <div style={{ fontSize: "10px", color: "#64748b", marginTop: "2px" }}>
                      성공률·정확도·연속실패·에피소드수 종합
                    </div>
                  </div>
                  <div style={{ display: "flex", alignItems: "baseline", gap: "4px", flexShrink: 0 }}>
                    <span
                      style={{
                        fontSize: "28px",
                        fontWeight: 800,
                        color:
                          experienceStats.healthScore >= 70
                            ? "#34d399"
                            : experienceStats.healthScore >= 40
                              ? "#fbbf24"
                              : "#f87171",
                        letterSpacing: "-1px",
                      }}
                    >
                      {experienceStats.healthScore}
                    </span>
                    <span style={{ fontSize: "14px", color: "#64748b" }}>/100</span>
                  </div>
                  <div
                    style={{
                      width: "80px",
                      height: "8px",
                      borderRadius: "4px",
                      background: "#1e293b",
                      overflow: "hidden",
                      flexShrink: 0,
                    }}
                  >
                    <div
                      style={{
                        width: `${experienceStats.healthScore}%`,
                        height: "100%",
                        borderRadius: "4px",
                        background:
                          experienceStats.healthScore >= 70
                            ? "#34d399"
                            : experienceStats.healthScore >= 40
                              ? "#fbbf24"
                              : "#f87171",
                        transition: "width 0.4s ease",
                      }}
                    />
                  </div>
                </article>
              )}

              {experienceStats.topAgents && experienceStats.topAgents.length > 0 && (
                <div
                  style={{
                    borderRadius: "10px",
                    border: "1px solid rgba(148, 163, 184, 0.18)",
                    background: "rgba(15, 23, 42, 0.5)",
                    padding: "8px 10px",
                  }}
                >
                  <div style={{ fontSize: "11px", color: "#94a3b8", marginBottom: "6px" }}>
                    에이전트 경험 랭킹
                  </div>
                  <div style={{ display: "grid", gap: "4px" }}>
                    {experienceStats.topAgents.map((agent: AgentExperienceSummary) => (
                      <div
                        key={agent.agentId}
                        style={{
                          display: "flex",
                          justifyContent: "space-between",
                          alignItems: "center",
                          fontSize: "11px",
                          color: "#cbd5e1",
                        }}
                      >
                        <span
                          style={{
                            overflow: "hidden",
                            textOverflow: "ellipsis",
                            whiteSpace: "nowrap",
                            maxWidth: "120px",
                          }}
                          title={agent.agentId}
                        >
                          {agent.agentId}
                        </span>
                        <div style={{ display: "flex", gap: "8px", flexShrink: 0, fontSize: "10px" }}>
                          <span
                            style={{
                              color:
                                agent.successRate >= 0.8
                                  ? "#34d399"
                                  : agent.successRate >= 0.5
                                    ? "#fbbf24"
                                    : "#f87171",
                            }}
                            title="성공률"
                          >
                            {(agent.successRate * 100).toFixed(0)}%성공
                          </span>
                          <span style={{ color: "#a5b4fc" }} title="경험 점수">
                            {agent.experienceScore > 0 ? "+" : ""}{agent.experienceScore}pt
                          </span>
                          <span style={{ color: "#64748b" }} title="에피소드 수">
                            {agent.episodeCount}건
                          </span>
                        </div>
                      </div>
                    ))}
                  </div>
                </div>
              )}
            </div>
          )}
        </div>

        {agentHeatmap && agentHeatmap.rows.length > 0 && (
          <div
            style={{
              borderRadius: "10px",
              border: "1px solid rgba(148, 163, 184, 0.18)",
              background: "rgba(15, 23, 42, 0.5)",
              padding: "8px 10px",
              marginTop: "8px",
            }}
          >
            <div style={{ fontSize: "11px", color: "#94a3b8", marginBottom: "8px" }}>
              에이전트 × 단계 성공률 히트맵
            </div>
            <div style={{ display: "grid", gridTemplateColumns: `140px repeat(${agentHeatmap.stages.length}, 1fr)`, gap: "3px", marginBottom: "4px" }}>
              <div style={{ fontSize: "10px", color: "#64748b" }}>에이전트</div>
              {agentHeatmap.stages.map((stage) => (
                <div key={stage} style={{ fontSize: "10px", color: "#64748b", textAlign: "center" }}>{stage}</div>
              ))}
            </div>
            {agentHeatmap.rows.map((row) => (
              <div
                key={row.agentId}
                style={{ display: "grid", gridTemplateColumns: `140px repeat(${agentHeatmap.stages.length}, 1fr)`, gap: "3px", marginBottom: "3px" }}
              >
                <div
                  style={{ fontSize: "10px", color: "#cbd5e1", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}
                  title={row.agentId}
                >
                  {row.agentId}
                </div>
                {agentHeatmap.stages.map((stage) => {
                  const rate = row.stageSuccessRates[stage];
                  const total = row.stageTotalCounts[stage] ?? 0;
                  const background =
                    rate === undefined
                      ? "rgba(30,41,59,0.4)"
                      : rate >= 0.8
                        ? "rgba(52,211,153,0.25)"
                        : rate >= 0.5
                          ? "rgba(251,191,36,0.25)"
                          : "rgba(248,113,113,0.25)";
                  const textColor =
                    rate === undefined
                      ? "#475569"
                      : rate >= 0.8
                        ? "#34d399"
                        : rate >= 0.5
                          ? "#fbbf24"
                          : "#f87171";
                  return (
                    <div
                      key={stage}
                      title={rate !== undefined ? `${stage}: ${(rate * 100).toFixed(0)}% (${total}건)` : `${stage}: 데이터 없음`}
                      style={{ textAlign: "center", fontSize: "10px", background, borderRadius: "4px", padding: "2px 0", color: textColor }}
                    >
                      {rate !== undefined ? `${(rate * 100).toFixed(0)}%` : "—"}
                    </div>
                  );
                })}
              </div>
            ))}
          </div>
        )}

        {cycleCompletion && (
          <div style={{ background: "#1a1a2e", border: "1px solid #333", borderRadius: 8, padding: 16, marginBottom: 16, marginTop: 8 }}>
            <div style={{ fontWeight: 700, color: "#e0e0e0", marginBottom: 8, fontSize: 12 }}>
              사이클 완료율
            </div>
            <div style={{ display: "flex", gap: 16, alignItems: "center" }}>
              <div style={{ textAlign: "center" }}>
                <div style={{ fontSize: 28, fontWeight: 700, color: cycleCompletion.successRate >= 0.7 ? "#4ade80" : cycleCompletion.successRate >= 0.4 ? "#facc15" : "#f87171" }}>
                  {Math.round(cycleCompletion.successRate * 100)}%
                </div>
                <div style={{ fontSize: 11, color: "#888" }}>성공률</div>
              </div>
              <div style={{ flex: 1, display: "grid", gridTemplateColumns: "1fr 1fr 1fr", gap: 8 }}>
                <div style={{ textAlign: "center", background: "#0f0f1a", borderRadius: 6, padding: "8px 4px" }}>
                  <div style={{ fontSize: 18, fontWeight: 700, color: "#e0e0e0" }}>{cycleCompletion.totalCycles}</div>
                  <div style={{ fontSize: 10, color: "#666" }}>전체</div>
                </div>
                <div style={{ textAlign: "center", background: "#0f0f1a", borderRadius: 6, padding: "8px 4px" }}>
                  <div style={{ fontSize: 18, fontWeight: 700, color: "#4ade80" }}>{cycleCompletion.successCount}</div>
                  <div style={{ fontSize: 10, color: "#666" }}>성공</div>
                </div>
                <div style={{ textAlign: "center", background: "#0f0f1a", borderRadius: 6, padding: "8px 4px" }}>
                  <div style={{ fontSize: 18, fontWeight: 700, color: "#f87171" }}>{cycleCompletion.failureCount}</div>
                  <div style={{ fontSize: 10, color: "#666" }}>실패</div>
                </div>
              </div>
            </div>
          </div>
        )}

        {directiveHistory && directiveHistory.items.length > 0 && (
          <div style={{ background: "#1a1a2e", border: "1px solid #333", borderRadius: 8, padding: 16, marginBottom: 16, marginTop: 8 }}>
            <div style={{ fontWeight: 700, color: "#e0e0e0", marginBottom: 8, fontSize: 12 }}>
              CEO 지시 이력
            </div>
            <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
              {directiveHistory.items.slice(0, 5).map((item) => {
                const successRate = item.episodeCount > 0 ? item.successCount / item.episodeCount : null;
                const dotColor =
                  successRate === null
                    ? "#888"
                    : successRate >= 0.7
                      ? "#4ade80"
                      : successRate >= 0.4
                        ? "#facc15"
                        : "#f87171";
                return (
                  <div key={item.directiveId} style={{ display: "flex", alignItems: "center", gap: 8, background: "#0f0f1a", borderRadius: 6, padding: "6px 10px" }}>
                    <div style={{ width: 8, height: 8, borderRadius: "50%", background: dotColor, flexShrink: 0 }} />
                    <div style={{ flex: 1, fontSize: 11, color: "#ccc", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                      {item.instructionPreview}
                    </div>
                    <div style={{ fontSize: 10, color: "#888", flexShrink: 0 }}>ep:{item.episodeCount}</div>
                  </div>
                );
              })}
            </div>
          </div>
        )}

        {experienceTimeline && experienceTimeline.items.length > 0 && (
          <div
            style={{
              borderRadius: "10px",
              border: "1px solid rgba(148, 163, 184, 0.18)",
              background: "rgba(15, 23, 42, 0.5)",
              padding: "8px 10px",
              marginTop: "8px",
            }}
          >
            <div
              style={{
                fontSize: "11px",
                color: "#94a3b8",
                marginBottom: "6px",
              }}
            >
              최근 {experienceTimeline.days}일 활동
            </div>
            <div
              style={{
                display: "flex",
                alignItems: "flex-end",
                gap: "2px",
                height: "32px",
              }}
            >
              {experienceTimeline.items.map((item: EpisodeDayItem) => {
                const maxTotal = Math.max(
                  1,
                  ...experienceTimeline.items.map(
                    (timelineItem: EpisodeDayItem) => timelineItem.totalCount,
                  ),
                );
                const barHeight = Math.max(
                  2,
                  Math.round((item.totalCount / maxTotal) * 28),
                );
                const hasFailure = item.failureCount > 0;
                const allFailed =
                  item.failureCount > 0 && item.successCount === 0;
                return (
                  <div
                    key={item.date}
                    title={`${item.date}: 성공${item.successCount} 실패${item.failureCount}`}
                    style={{
                      flex: 1,
                      height: `${barHeight}px`,
                      borderRadius: "2px",
                      background:
                        item.totalCount === 0
                          ? "rgba(100,116,139,0.15)"
                          : allFailed
                            ? "#f87171"
                            : hasFailure
                              ? "#fbbf24"
                              : "#34d399",
                      cursor: "default",
                      alignSelf: "flex-end",
                      minHeight: "2px",
                    }}
                  />
                );
              })}
            </div>
            <div
              style={{
                display: "flex",
                justifyContent: "space-between",
                fontSize: "9px",
                color: "#475569",
                marginTop: "2px",
              }}
            >
              <span>
                {experienceTimeline.items[0]?.date.slice(5) ?? ""}
              </span>
              <span>
                {experienceTimeline.items[
                  experienceTimeline.items.length - 1
                ]?.date.slice(5) ?? ""}
              </span>
            </div>
          </div>
        )}
      </section>
    </>
  );
}
