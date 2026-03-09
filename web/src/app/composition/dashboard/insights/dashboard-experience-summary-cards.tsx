import type { ExperienceStats } from "@/features/runtime-control/model/runtime-types";
import { DashboardExperienceMetricCard } from "@/app/composition/dashboard/insights/dashboard-experience-metric-card";
import {
  DashboardExperienceRecentAccuracyTrend,
  DashboardExperienceSuccessTrend,
} from "@/app/composition/dashboard/insights/dashboard-experience-trend-cards";

interface DashboardExperienceSummaryCardsProps {
  experienceStats: ExperienceStats;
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
