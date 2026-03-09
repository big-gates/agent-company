import type { CycleCompletion } from "@/features/runtime-control/model/runtime-types";

interface DashboardCycleCompletionSectionProps {
  cycleCompletion?: CycleCompletion;
}

function resolveCycleSuccessColor(successRate: number) {
  if (successRate >= 0.7) {
    return "#4ade80";
  }

  if (successRate >= 0.4) {
    return "#facc15";
  }

  return "#f87171";
}

interface DashboardCycleCompletionMetricCardProps {
  color: string;
  label: string;
  value: number;
}

function DashboardCycleCompletionMetricCard({
  color,
  label,
  value,
}: DashboardCycleCompletionMetricCardProps) {
  return (
    <div
      style={{ textAlign: "center", background: "#0f0f1a", borderRadius: 6, padding: "8px 4px" }}
    >
      <div style={{ fontSize: 18, fontWeight: 700, color }}>{value}</div>
      <div style={{ fontSize: 10, color: "#666" }}>{label}</div>
    </div>
  );
}

export function DashboardCycleCompletionSection({
  cycleCompletion,
}: DashboardCycleCompletionSectionProps) {
  if (!cycleCompletion) {
    return null;
  }

  return (
    <div
      style={{
        background: "#1a1a2e",
        border: "1px solid #333",
        borderRadius: 8,
        padding: 16,
        marginBottom: 16,
        marginTop: 8,
      }}
    >
      <div style={{ fontWeight: 700, color: "#e0e0e0", marginBottom: 8, fontSize: 12 }}>
        사이클 완료율
      </div>
      <div style={{ display: "flex", gap: 16, alignItems: "center" }}>
        <div style={{ textAlign: "center" }}>
          <div
            style={{
              fontSize: 28,
              fontWeight: 700,
              color: resolveCycleSuccessColor(cycleCompletion.successRate),
            }}
          >
            {Math.round(cycleCompletion.successRate * 100)}%
          </div>
          <div style={{ fontSize: 11, color: "#888" }}>성공률</div>
        </div>
        <div style={{ flex: 1, display: "grid", gridTemplateColumns: "1fr 1fr 1fr", gap: 8 }}>
          <DashboardCycleCompletionMetricCard
            color="#e0e0e0"
            label="전체"
            value={cycleCompletion.totalCycles}
          />
          <DashboardCycleCompletionMetricCard
            color="#4ade80"
            label="성공"
            value={cycleCompletion.successCount}
          />
          <DashboardCycleCompletionMetricCard
            color="#f87171"
            label="실패"
            value={cycleCompletion.failureCount}
          />
        </div>
      </div>
    </div>
  );
}
