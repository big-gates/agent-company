import type { ExperienceStats } from "@/features/runtime-control/model/runtime-types";

interface DashboardExperienceSummaryCardsProps {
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
