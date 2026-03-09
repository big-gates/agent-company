import type { CSSProperties } from "react";

function resolveSuccessTrendMeta(successRateAll: number, successRate7d: number) {
  const diff = successRate7d - successRateAll;
  const improving = diff > 0.05;
  const degrading = diff < -0.05;

  return {
    arrow: improving ? "↑" : degrading ? "↓" : "→",
    color: improving ? "#34d399" : degrading ? "#f87171" : "#94a3b8",
  };
}

function resolveRecentAccuracyBarColor(value: number) {
  if (value >= 0.8) {
    return "#34d399";
  }

  if (value >= 0.5) {
    return "#fbbf24";
  }

  return "#f87171";
}

export function DashboardExperienceSuccessTrend({
  successRateAll,
  successRate7d,
}: {
  successRateAll: number;
  successRate7d: number;
}) {
  const { arrow, color } = resolveSuccessTrendMeta(successRateAll, successRate7d);

  return (
    <span style={{ fontSize: "12px", fontWeight: 600, color }}>
      {arrow} {(successRate7d * 100).toFixed(0)}%
      <span style={{ fontSize: "10px", fontWeight: 400, color: "#64748b" }}> 7d</span>
    </span>
  );
}

export function DashboardExperienceRecentAccuracyTrend({
  recentAccuracyTrend,
}: {
  recentAccuracyTrend: number[];
}) {
  if (recentAccuracyTrend.length === 0) {
    return <span style={{ fontSize: "11px", color: "#64748b" }}>데이터 없음</span>;
  }

  return (
    <div style={{ display: "flex", gap: "3px", alignItems: "flex-end", height: "24px" }}>
      {recentAccuracyTrend.map((value, index) => (
        <div
          key={`trend-${index}`}
          title={`${(value * 100).toFixed(1)}%`}
          style={buildRecentAccuracyBarStyle(value)}
        />
      ))}
    </div>
  );
}

function buildRecentAccuracyBarStyle(value: number): CSSProperties {
  return {
    width: "10px",
    height: `${Math.max(4, Math.round(value * 24))}px`,
    borderRadius: "2px",
    background: resolveRecentAccuracyBarColor(value),
  };
}
