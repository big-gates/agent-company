import type {
  AgentExperienceSummary,
  ExperienceStats,
} from "@/features/runtime-control/model/runtime-types";

interface DashboardExperienceTopAgentsPanelProps {
  experienceStats: ExperienceStats;
}

function resolveAgentSuccessColor(successRate: number) {
  if (successRate >= 0.8) {
    return "#34d399";
  }

  if (successRate >= 0.5) {
    return "#fbbf24";
  }

  return "#f87171";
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
                  color: resolveAgentSuccessColor(agent.successRate),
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
