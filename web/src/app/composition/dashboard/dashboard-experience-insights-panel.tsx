import type { ExperienceStats } from "@/features/runtime-control/model/runtime-types";

interface DashboardExperienceInsightsPanelProps {
  experienceStats: ExperienceStats;
}

export function DashboardExperienceInsightsPanel({
  experienceStats,
}: DashboardExperienceInsightsPanelProps) {
  if (experienceStats.topInsights.length === 0) {
    return null;
  }

  return (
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
          <li key={`insight-${index}`} style={{ marginBottom: "2px" }}>
            {insight}
          </li>
        ))}
      </ul>
    </div>
  );
}
