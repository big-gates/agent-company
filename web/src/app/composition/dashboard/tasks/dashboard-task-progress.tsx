interface DashboardTaskProgressProps {
  agentProgress: number;
}

export function DashboardTaskProgress({ agentProgress }: DashboardTaskProgressProps) {
  return (
    <div style={{ marginTop: "6px" }}>
      <div
        style={{
          height: "4px",
          borderRadius: "2px",
          background: "#1e293b",
          overflow: "hidden",
        }}
      >
        <div
          style={{
            height: "100%",
            width: `${agentProgress}%`,
            background: "#38bdf8",
            transition: "width 0.3s ease",
          }}
        />
      </div>
      <span style={{ fontSize: "11px", color: "#94a3b8" }}>WORK {agentProgress}%</span>
    </div>
  );
}
