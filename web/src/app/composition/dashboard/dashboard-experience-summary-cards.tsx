import type { CSSProperties, ReactNode } from "react";

import type { ExperienceStats } from "@/features/runtime-control/model/runtime-types";

interface DashboardExperienceSummaryCardsProps {
  experienceStats: ExperienceStats;
}

interface DashboardExperienceMetricCardProps {
  children: ReactNode;
  minWidth: string;
  flex: string;
}

function DashboardExperienceMetricCard({
  children,
  flex,
  minWidth,
}: DashboardExperienceMetricCardProps) {
  return (
    <article
      style={{
        minWidth,
        flex,
        borderRadius: "10px",
        border: "1px solid rgba(148, 163, 184, 0.18)",
        background: "rgba(15, 23, 42, 0.5)",
        padding: "8px 10px",
      }}
    >
      {children}
    </article>
  );
}

function resolveReviewCompletionColor(avgReviewCompletionPct: number) {
  if (avgReviewCompletionPct >= 80) {
    return "#34d399";
  }

  if (avgReviewCompletionPct >= 50) {
    return "#fbbf24";
  }

  return "#f87171";
}

function resolveSuccessTrendMeta(successRateAll: number, successRate7d: number) {
  const diff = successRate7d - successRateAll;
  const improving = diff > 0.05;
  const degrading = diff < -0.05;

  return {
    arrow: improving ? "↑" : degrading ? "↓" : "→",
    color: improving ? "#34d399" : degrading ? "#f87171" : "#94a3b8",
  };
}

function resolveRecentAccuracyBarColor(value: number) {
  if (value >= 0.8) {
    return "#34d399";
  }

  if (value >= 0.5) {
    return "#fbbf24";
  }

  return "#f87171";
}

export function DashboardExperienceSummaryCards({
  experienceStats,
}: DashboardExperienceSummaryCardsProps) {
  return (
    <div style={{ display: "flex", gap: "8px", flexWrap: "wrap" }}>
      <DashboardExperienceMetricCard minWidth="120px" flex="1 1 120px">
        <div style={{ fontSize: "11px", color: "#94a3b8" }}>평균 파일 정확도</div>
        <div style={{ fontSize: "14px", color: "#34d399", fontWeight: 700 }}>
          {experienceStats.avgFileAccuracy != null
            ? `${(experienceStats.avgFileAccuracy * 100).toFixed(1)}%`
            : "—"}
        </div>
      </DashboardExperienceMetricCard>

      {experienceStats.avgReviewCompletionPct != null && (
        <DashboardExperienceMetricCard minWidth="120px" flex="1 1 120px">
          <div style={{ fontSize: "11px", color: "#94a3b8" }}>평균 REVIEW 달성률</div>
          <div
            style={{
              fontSize: "14px",
              fontWeight: 700,
              color: resolveReviewCompletionColor(experienceStats.avgReviewCompletionPct),
            }}
          >
            {experienceStats.avgReviewCompletionPct.toFixed(1)}%
          </div>
        </DashboardExperienceMetricCard>
      )}

      <DashboardExperienceMetricCard minWidth="140px" flex="1 1 140px">
        <div style={{ fontSize: "11px", color: "#94a3b8", marginBottom: "4px" }}>
          성공률 트렌드
        </div>
        <div style={{ display: "flex", alignItems: "baseline", gap: "6px" }}>
          <span style={{ fontSize: "14px", fontWeight: 700, color: "#e2e8f0" }}>
            {(experienceStats.successRateAll * 100).toFixed(0)}%
          </span>
          <span style={{ fontSize: "10px", color: "#64748b" }}>전체</span>
          {experienceStats.successRate7d != null && (
            <DashboardExperienceSuccessTrend
              successRateAll={experienceStats.successRateAll}
              successRate7d={experienceStats.successRate7d}
            />
          )}
        </div>
        <div style={{ fontSize: "10px", color: "#64748b", marginTop: "2px" }}>
          실패 {experienceStats.totalFailures}건 / 총 {experienceStats.totalEpisodes}건
        </div>
      </DashboardExperienceMetricCard>

      <DashboardExperienceMetricCard minWidth="160px" flex="2 1 160px">
        <div style={{ fontSize: "11px", color: "#94a3b8", marginBottom: "4px" }}>
          최근 정확도 트렌드
        </div>
        <DashboardExperienceRecentAccuracyTrend
          recentAccuracyTrend={experienceStats.recentAccuracyTrend}
        />
      </DashboardExperienceMetricCard>
    </div>
  );
}

function DashboardExperienceSuccessTrend({
  successRateAll,
  successRate7d,
}: {
  successRateAll: number;
  successRate7d: number;
}) {
  const { arrow, color } = resolveSuccessTrendMeta(successRateAll, successRate7d);

  return (
    <span style={{ fontSize: "12px", fontWeight: 600, color }}>
      {arrow} {(successRate7d * 100).toFixed(0)}%
      <span style={{ fontSize: "10px", fontWeight: 400, color: "#64748b" }}> 7d</span>
    </span>
  );
}

function DashboardExperienceRecentAccuracyTrend({
  recentAccuracyTrend,
}: {
  recentAccuracyTrend: number[];
}) {
  if (recentAccuracyTrend.length === 0) {
    return <span style={{ fontSize: "11px", color: "#64748b" }}>데이터 없음</span>;
  }

  return (
    <div style={{ display: "flex", gap: "3px", alignItems: "flex-end", height: "24px" }}>
      {recentAccuracyTrend.map((value, index) => (
        <div
          key={`trend-${index}`}
          title={`${(value * 100).toFixed(1)}%`}
          style={buildRecentAccuracyBarStyle(value)}
        />
      ))}
    </div>
  );
}

function buildRecentAccuracyBarStyle(value: number): CSSProperties {
  return {
    width: "10px",
    height: `${Math.max(4, Math.round(value * 24))}px`,
    borderRadius: "2px",
    background: resolveRecentAccuracyBarColor(value),
  };
}
