import type { RuntimeMetricsResponse } from "@/features/runtime-control/model/runtime-types";

interface DashboardInsightsContextWarningPanelProps {
  contextWarnings: RuntimeMetricsResponse["contextWarnings"];
}

export function DashboardInsightsContextWarningPanel({
  contextWarnings,
}: DashboardInsightsContextWarningPanelProps) {
  if (contextWarnings.length === 0) {
    return null;
  }

  const latestContextWarning = contextWarnings[0];

  return (
    <div
      style={{
        marginTop: "10px",
        padding: "10px 12px",
        borderRadius: "10px",
        border: "1px solid rgba(245, 158, 11, 0.38)",
        background: "rgba(120, 53, 15, 0.22)",
      }}
    >
      <div style={{ fontSize: "12px", color: "#fbbf24", fontWeight: 700 }}>
        Context Degraded Warning
      </div>
      <div style={{ fontSize: "11px", color: "#fde68a", marginTop: "4px" }}>
        최근 경고 {contextWarnings.length}건
        {latestContextWarning
          ? ` · stage=${latestContextWarning.stage || "unknown"} · agent=${latestContextWarning.agent || "unknown"}`
          : ""}
      </div>
      {latestContextWarning && latestContextWarning.reasons.length > 0 && (
        <ul
          style={{
            margin: "8px 0 0",
            paddingLeft: "18px",
            color: "#fde68a",
            fontSize: "11px",
          }}
        >
          {latestContextWarning.reasons.slice(0, 3).map((reason, index) => (
            <li key={`context-warning-reason-${index}`}>{reason}</li>
          ))}
        </ul>
      )}
    </div>
  );
}
