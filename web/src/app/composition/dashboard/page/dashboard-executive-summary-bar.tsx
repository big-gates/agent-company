interface DashboardExecutiveSummaryBarProps {
  liveAgentCount: number;
  totalTasks: number;
  issueCount: number;
}

export function DashboardExecutiveSummaryBar({
  liveAgentCount,
  totalTasks,
  issueCount,
}: DashboardExecutiveSummaryBarProps) {
  return (
    <div
      style={{
        position: "fixed",
        top: "20px",
        left: "50%",
        transform: "translateX(-50%)",
        zIndex: 250,
        display: "flex",
        gap: "16px",
        padding: "12px 24px",
        background: "rgba(15, 23, 42, 0.85)",
        backdropFilter: "blur(20px)",
        borderRadius: "16px",
        border: "1px solid rgba(255, 255, 255, 0.08)",
        boxShadow: "0 10px 40px rgba(0, 0, 0, 0.3)",
      }}
    >
      <div style={{ display: "flex", flexDirection: "column" }}>
        <span
          style={{
            fontSize: "10px",
            color: "var(--ac-ref-color-slate400)",
            textTransform: "uppercase",
            letterSpacing: "1px",
          }}
        >
          Active Agents
        </span>
        <span
          style={{
            fontSize: "20px",
            fontWeight: "800",
            color: "var(--ac-ref-color-slate100)",
          }}
        >
          {liveAgentCount}
        </span>
      </div>
      <div style={{ width: "1px", background: "rgba(255, 255, 255, 0.1)", margin: "4px 0" }} />
      <div style={{ display: "flex", flexDirection: "column" }}>
        <span
          style={{
            fontSize: "10px",
            color: "var(--ac-ref-color-slate400)",
            textTransform: "uppercase",
            letterSpacing: "1px",
          }}
        >
          Total Tasks
        </span>
        <span
          style={{
            fontSize: "20px",
            fontWeight: "800",
            color: "var(--ac-ref-color-slate100)",
          }}
        >
          {totalTasks}
        </span>
      </div>
      <div style={{ width: "1px", background: "rgba(255, 255, 255, 0.1)", margin: "4px 0" }} />
      <div style={{ display: "flex", flexDirection: "column" }}>
        <span
          style={{
            fontSize: "10px",
            color: "var(--ac-ref-color-slate400)",
            textTransform: "uppercase",
            letterSpacing: "1px",
          }}
        >
          Issues
        </span>
        <span
          style={{
            fontSize: "20px",
            fontWeight: "800",
            color: "var(--ac-ref-color-red500)",
          }}
        >
          {issueCount}
        </span>
      </div>
    </div>
  );
}
