import type { ExperienceStats } from "@/features/runtime-control/model/runtime-types";

interface DashboardExperienceRecentEpisodesPanelProps {
  experienceStats: ExperienceStats;
}

function resolveEpisodeAccuracyColor(fileAccuracy: number) {
  if (fileAccuracy >= 0.8) {
    return "#34d399";
  }

  if (fileAccuracy >= 0.5) {
    return "#fbbf24";
  }

  return "#f87171";
}

export function DashboardExperienceRecentEpisodesPanel({
  experienceStats,
}: DashboardExperienceRecentEpisodesPanelProps) {
  return (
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
                <span style={{ color: resolveEpisodeAccuracyColor(episode.fileAccuracy) }}>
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
  );
}
