import type { AgentHeatmap } from "@/features/runtime-control/model/runtime-types";

interface DashboardAgentHeatmapSectionProps {
  agentHeatmap?: AgentHeatmap;
}

function resolveHeatmapCellBackground(rate: number | undefined) {
  if (rate === undefined) {
    return "rgba(30,41,59,0.4)";
  }

  if (rate >= 0.8) {
    return "rgba(52,211,153,0.25)";
  }

  if (rate >= 0.5) {
    return "rgba(251,191,36,0.25)";
  }

  return "rgba(248,113,113,0.25)";
}

function resolveHeatmapCellTextColor(rate: number | undefined) {
  if (rate === undefined) {
    return "#475569";
  }

  if (rate >= 0.8) {
    return "#34d399";
  }

  if (rate >= 0.5) {
    return "#fbbf24";
  }

  return "#f87171";
}

export function DashboardAgentHeatmapSection({
  agentHeatmap,
}: DashboardAgentHeatmapSectionProps) {
  if (!agentHeatmap || agentHeatmap.rows.length === 0) {
    return null;
  }

  return (
    <div
      style={{
        borderRadius: "10px",
        border: "1px solid rgba(148, 163, 184, 0.18)",
        background: "rgba(15, 23, 42, 0.5)",
        padding: "8px 10px",
        marginTop: "8px",
      }}
    >
      <div style={{ fontSize: "11px", color: "#94a3b8", marginBottom: "8px" }}>
        에이전트 × 단계 성공률 히트맵
      </div>
      <div
        style={{
          display: "grid",
          gridTemplateColumns: `140px repeat(${agentHeatmap.stages.length}, 1fr)`,
          gap: "3px",
          marginBottom: "4px",
        }}
      >
        <div style={{ fontSize: "10px", color: "#64748b" }}>에이전트</div>
        {agentHeatmap.stages.map((stage) => (
          <div key={stage} style={{ fontSize: "10px", color: "#64748b", textAlign: "center" }}>
            {stage}
          </div>
        ))}
      </div>
      {agentHeatmap.rows.map((row) => (
        <div
          key={row.agentId}
          style={{
            display: "grid",
            gridTemplateColumns: `140px repeat(${agentHeatmap.stages.length}, 1fr)`,
            gap: "3px",
            marginBottom: "3px",
          }}
        >
          <div
            style={{
              fontSize: "10px",
              color: "#cbd5e1",
              overflow: "hidden",
              textOverflow: "ellipsis",
              whiteSpace: "nowrap",
            }}
            title={row.agentId}
          >
            {row.agentId}
          </div>
          {agentHeatmap.stages.map((stage) => {
            const rate = row.stageSuccessRates[stage];
            const total = row.stageTotalCounts[stage] ?? 0;

            return (
              <div
                key={stage}
                title={
                  rate !== undefined
                    ? `${stage}: ${(rate * 100).toFixed(0)}% (${total}건)`
                    : `${stage}: 데이터 없음`
                }
                style={{
                  textAlign: "center",
                  fontSize: "10px",
                  background: resolveHeatmapCellBackground(rate),
                  borderRadius: "4px",
                  padding: "2px 0",
                  color: resolveHeatmapCellTextColor(rate),
                }}
              >
                {rate !== undefined ? `${(rate * 100).toFixed(0)}%` : "—"}
              </div>
            );
          })}
        </div>
      ))}
    </div>
  );
}
