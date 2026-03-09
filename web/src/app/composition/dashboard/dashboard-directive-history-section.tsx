import type { DirectiveHistory } from "@/features/runtime-control/model/runtime-types";

interface DashboardDirectiveHistorySectionProps {
  directiveHistory?: DirectiveHistory;
}

function resolveDirectiveHistoryDotColor(successRate: number | null) {
  if (successRate === null) {
    return "#888";
  }

  if (successRate >= 0.7) {
    return "#4ade80";
  }

  if (successRate >= 0.4) {
    return "#facc15";
  }

  return "#f87171";
}

export function DashboardDirectiveHistorySection({
  directiveHistory,
}: DashboardDirectiveHistorySectionProps) {
  if (!directiveHistory || directiveHistory.items.length === 0) {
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
        CEO 지시 이력
      </div>
      <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
        {directiveHistory.items.slice(0, 5).map((item) => {
          const successRate =
            item.episodeCount > 0 ? item.successCount / item.episodeCount : null;

          return (
            <div
              key={item.directiveId}
              style={{
                display: "flex",
                alignItems: "center",
                gap: 8,
                background: "#0f0f1a",
                borderRadius: 6,
                padding: "6px 10px",
              }}
            >
              <div
                style={{
                  width: 8,
                  height: 8,
                  borderRadius: "50%",
                  background: resolveDirectiveHistoryDotColor(successRate),
                  flexShrink: 0,
                }}
              />
              <div
                style={{
                  flex: 1,
                  fontSize: 11,
                  color: "#ccc",
                  overflow: "hidden",
                  textOverflow: "ellipsis",
                  whiteSpace: "nowrap",
                }}
              >
                {item.instructionPreview}
              </div>
              <div style={{ fontSize: 10, color: "#888", flexShrink: 0 }}>
                ep:{item.episodeCount}
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
}
