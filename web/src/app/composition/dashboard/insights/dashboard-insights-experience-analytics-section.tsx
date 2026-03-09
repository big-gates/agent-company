import type { ExperienceStats } from "@/features/runtime-control/model/runtime-types";

import {
  DashboardExperienceFailureBanner,
  DashboardExperienceHealthScorePanel,
  DashboardExperienceInsightsPanel,
  DashboardExperienceRecentEpisodesPanel,
  DashboardExperienceSummaryCards,
  DashboardExperienceTopAgentsPanel,
} from "./dashboard-experience-analytics-panels";

interface DashboardExperienceAnalyticsSectionProps {
  experienceStats?: ExperienceStats;
}

export function DashboardExperienceAnalyticsSection({
  experienceStats,
}: DashboardExperienceAnalyticsSectionProps) {
  if (!experienceStats || experienceStats.totalEpisodes === 0) {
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
            Experience Analytics
          </strong>
          <span style={{ fontSize: "11px", color: "#94a3b8" }}>수집 대기</span>
        </div>
        <p className="ceo-feedback-meta" style={{ margin: 0 }}>
          사이클 완료 후 경험 데이터가 쌓이면 통계가 표시됩니다.
        </p>
      </div>
    );
  }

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
          Experience Analytics
        </strong>
        <span style={{ fontSize: "11px", color: "#94a3b8" }}>
          총 {experienceStats.totalEpisodes}개 에피소드
        </span>
      </div>
      <div style={{ display: "grid", gap: "8px" }}>
        <DashboardExperienceFailureBanner experienceStats={experienceStats} />
        <DashboardExperienceSummaryCards experienceStats={experienceStats} />
        <DashboardExperienceInsightsPanel experienceStats={experienceStats} />
        <DashboardExperienceRecentEpisodesPanel experienceStats={experienceStats} />
        <DashboardExperienceHealthScorePanel experienceStats={experienceStats} />
        <DashboardExperienceTopAgentsPanel experienceStats={experienceStats} />
      </div>
    </div>
  );
}
