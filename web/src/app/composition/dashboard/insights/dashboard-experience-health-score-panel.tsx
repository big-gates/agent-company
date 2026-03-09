import type { ExperienceStats } from "@/features/runtime-control/model/runtime-types";

interface DashboardExperienceHealthScorePanelProps {
  experienceStats: ExperienceStats;
}

function resolveHealthScoreColor(healthScore: number) {
  if (healthScore >= 70) {
    return "#34d399";
  }

  if (healthScore >= 40) {
    return "#fbbf24";
  }

  return "#f87171";
}

export function DashboardExperienceHealthScorePanel({
  experienceStats,
}: DashboardExperienceHealthScorePanelProps) {
  if (experienceStats.healthScore === undefined) {
    return null;
  }

  const healthScoreColor = resolveHealthScoreColor(experienceStats.healthScore);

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
            color: healthScoreColor,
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
            background: healthScoreColor,
            transition: "width 0.4s ease",
          }}
        />
      </div>
    </article>
  );
}
