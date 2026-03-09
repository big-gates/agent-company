import type { ExperienceStats } from "@/features/runtime-control/model/runtime-types";

interface DashboardExperienceSummaryCardsProps {
  experienceStats: ExperienceStats;
}

interface DashboardExperienceHealthScorePanelProps {
  experienceStats: ExperienceStats;
}

export function DashboardExperienceFailureBanner({
  experienceStats,
}: DashboardExperienceSummaryCardsProps) {
  if (experienceStats.consecutiveFailures < 3) {
    return null;
  }

  return (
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
  );
}

export function DashboardExperienceSummaryCards({
  experienceStats,
}: DashboardExperienceSummaryCardsProps) {
  return (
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
          {experienceStats.successRate7d != null &&
            (() => {
              const diff = experienceStats.successRate7d - experienceStats.successRateAll;
              const improving = diff > 0.05;
              const degrading = diff < -0.05;
              const arrow = improving ? "↑" : degrading ? "↓" : "→";
              const color = improving ? "#34d399" : degrading ? "#f87171" : "#94a3b8";
              return (
                <span style={{ fontSize: "12px", fontWeight: 600, color }}>
                  {arrow} {(experienceStats.successRate7d * 100).toFixed(0)}%
                  <span style={{ fontSize: "10px", fontWeight: 400, color: "#64748b" }}>
                    {" "}
                    7d
                  </span>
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
  );
}

export function DashboardExperienceHealthScorePanel({
  experienceStats,
}: DashboardExperienceHealthScorePanelProps) {
  if (experienceStats.healthScore === undefined) {
    return null;
  }

  return (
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
  );
}
