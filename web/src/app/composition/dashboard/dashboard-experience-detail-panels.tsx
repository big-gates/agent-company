import type {
  AgentExperienceSummary,
  ExperienceStats,
} from "@/features/runtime-control/model/runtime-types";

interface DashboardExperienceInsightsPanelProps {
  experienceStats: ExperienceStats;
}

interface DashboardExperienceRecentEpisodesPanelProps {
  experienceStats: ExperienceStats;
}

interface DashboardExperienceTopAgentsPanelProps {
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
  );
}

export function DashboardExperienceTopAgentsPanel({
  experienceStats,
}: DashboardExperienceTopAgentsPanelProps) {
  if (!experienceStats.topAgents || experienceStats.topAgents.length === 0) {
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
                {agent.experienceScore > 0 ? "+" : ""}
                {agent.experienceScore}pt
              </span>
              <span style={{ color: "#64748b" }} title="에피소드 수">
                {agent.episodeCount}건
              </span>
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}
