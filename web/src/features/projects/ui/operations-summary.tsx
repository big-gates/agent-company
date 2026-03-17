import { useQuery } from "@tanstack/react-query";
import { getOperationsSummary } from "@/shared/api/project-api";
import { projectQueryKeys } from "@/shared/api/project-query-keys";

interface OperationsSummaryProps {
  projectId: string;
}

export function OperationsSummary({ projectId }: OperationsSummaryProps) {
  const summaryQuery = useQuery({
    queryKey: projectQueryKeys.operationsSummary.all(projectId),
    queryFn: () => getOperationsSummary(projectId),
    refetchInterval: 30000,
  });

  if (summaryQuery.isLoading) {
    return (
      <div style={{ padding: "16px", color: "#999", fontSize: "13px" }}>
        Loading operations summary...
      </div>
    );
  }

  if (summaryQuery.isError || !summaryQuery.data) {
    return null;
  }

  const s = summaryQuery.data;
  const budgetColor =
    s.budget_usage_pct >= 1.0
      ? "#f44336"
      : s.budget_usage_pct >= 0.8
        ? "#ff9800"
        : "#4caf50";

  const qualityColor =
    s.avg_quality_7d >= 0.7
      ? "#4caf50"
      : s.avg_quality_7d >= 0.5
        ? "#ff9800"
        : "#f44336";

  return (
    <section
      style={{
        marginTop: "16px",
        padding: "16px",
        background: "rgba(255,255,255,0.03)",
        borderRadius: "12px",
        border: "1px solid rgba(255,255,255,0.08)",
      }}
    >
      <h3
        style={{
          margin: "0 0 12px 0",
          fontSize: "14px",
          fontWeight: 600,
          color: "var(--md-sys-color-on-surface, #e6e0e9)",
        }}
      >
        Operations Summary
      </h3>

      {/* Cards grid */}
      <div
        style={{
          display: "grid",
          gridTemplateColumns: "repeat(auto-fit, minmax(140px, 1fr))",
          gap: "10px",
          marginBottom: "12px",
        }}
      >
        {/* Budget */}
        <div style={cardStyle}>
          <span style={{ fontSize: "20px", fontWeight: 700, color: budgetColor }}>
            {(s.budget_usage_pct * 100).toFixed(0)}%
          </span>
          <span style={labelStyle}>Budget Used</span>
        </div>

        {/* Avg Quality */}
        <div style={cardStyle}>
          <span style={{ fontSize: "20px", fontWeight: 700, color: qualityColor }}>
            {s.avg_quality_7d.toFixed(2)}
          </span>
          <span style={labelStyle}>Avg Quality (7d)</span>
        </div>

        {/* Avg Cost */}
        <div style={cardStyle}>
          <span style={{ fontSize: "20px", fontWeight: 700, color: "#90caf9" }}>
            ${s.avg_cost_7d.toFixed(4)}
          </span>
          <span style={labelStyle}>Avg Cost (7d)</span>
        </div>

        {/* Experiments */}
        <div style={cardStyle}>
          <span style={{ fontSize: "20px", fontWeight: 700, color: "#ce93d8" }}>
            {s.active_experiments}
          </span>
          <span style={labelStyle}>Active Experiments</span>
        </div>

        {/* Recommendations */}
        <div style={cardStyle}>
          <span style={{ fontSize: "20px", fontWeight: 700, color: "#ffcc80" }}>
            {s.pending_recommendations}
          </span>
          <span style={labelStyle}>Pending Recs</span>
        </div>

        {/* Feature flags */}
        <div style={cardStyle}>
          <div style={{ display: "flex", gap: "8px", fontSize: "12px" }}>
            <span style={{ color: s.optimizer_enabled ? "#4caf50" : "#666" }}>
              Optimizer {s.optimizer_enabled ? "ON" : "OFF"}
            </span>
          </div>
          <div style={{ fontSize: "12px" }}>
            <span style={{ color: s.shadow_enabled ? "#4caf50" : "#666" }}>
              Shadow {s.shadow_enabled ? "ON" : "OFF"}
            </span>
          </div>
          <span style={labelStyle}>Features</span>
        </div>
      </div>

      {/* Alerts */}
      {s.alerts.length > 0 && (
        <div style={{ display: "flex", flexDirection: "column", gap: "6px" }}>
          {s.alerts.map((alert: { severity: string; message: string }, i: number) => (
            <div
              key={i}
              style={{
                padding: "6px 10px",
                borderRadius: "6px",
                fontSize: "12px",
                background:
                  alert.severity === "critical"
                    ? "rgba(244,67,54,0.15)"
                    : alert.severity === "warning"
                      ? "rgba(255,152,0,0.15)"
                      : "rgba(33,150,243,0.1)",
                color:
                  alert.severity === "critical"
                    ? "#f44336"
                    : alert.severity === "warning"
                      ? "#ff9800"
                      : "#90caf9",
                border: `1px solid ${
                  alert.severity === "critical"
                    ? "rgba(244,67,54,0.3)"
                    : alert.severity === "warning"
                      ? "rgba(255,152,0,0.3)"
                      : "rgba(33,150,243,0.2)"
                }`,
              }}
            >
              {alert.severity.toUpperCase()}: {alert.message}
            </div>
          ))}
        </div>
      )}
    </section>
  );
}

const cardStyle: React.CSSProperties = {
  display: "flex",
  flexDirection: "column",
  alignItems: "center",
  gap: "4px",
  padding: "12px 8px",
  background: "rgba(255,255,255,0.04)",
  borderRadius: "8px",
  border: "1px solid rgba(255,255,255,0.06)",
};

const labelStyle: React.CSSProperties = {
  fontSize: "11px",
  color: "#999",
  textAlign: "center",
};
