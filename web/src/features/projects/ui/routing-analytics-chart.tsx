import { useQuery } from "@tanstack/react-query";
import { useState } from "react";
import { getRoutingTimeSeries } from "@/shared/api/project-api";
import type { TimeSeriesPoint } from "@/shared/api/project-api";
import { projectQueryKeys } from "@/shared/api/project-query-keys";

interface RoutingAnalyticsChartProps {
  projectId: string;
}

type MetricTab = "cost" | "quality" | "latency";

export function RoutingAnalyticsChart({ projectId }: RoutingAnalyticsChartProps) {
  const [activeTab, setActiveTab] = useState<MetricTab>("cost");
  const [days, setDays] = useState(30);

  const { data, isLoading } = useQuery({
    queryKey: [...projectQueryKeys.routingAnalytics.timeseries(projectId), days],
    queryFn: () => getRoutingTimeSeries(projectId, days),
  });

  const series = data?.series ?? [];
  if (isLoading) {
    return <div style={{ color: "#888", padding: "12px" }}>Loading timeseries...</div>;
  }
  if (series.length === 0) return null;

  const dates = [...new Set(series.map((p) => p.date))].sort();
  const models = [...new Set(series.map((p) => p.model_id))];
  const colors = ["#7eb8ff", "#ff7eb8", "#7effab", "#ffeb7e", "#b87eff", "#ff6b6b"];

  function getValue(point: TimeSeriesPoint): number {
    switch (activeTab) {
      case "cost": return point.avg_cost;
      case "quality": return point.avg_quality;
      case "latency": return point.avg_latency_ms;
    }
  }

  function formatValue(v: number): string {
    switch (activeTab) {
      case "cost": return `$${v.toFixed(4)}`;
      case "quality": return v.toFixed(3);
      case "latency": return `${v.toFixed(0)}ms`;
    }
  }

  // Group by date
  const byDate: Record<string, Record<string, TimeSeriesPoint>> = {};
  for (const p of series) {
    if (!byDate[p.date]) byDate[p.date] = {};
    byDate[p.date][p.model_id] = p;
  }

  const allValues = series.map(getValue);
  const maxVal = Math.max(...allValues, 0.001);

  const tabStyle = (tab: MetricTab): React.CSSProperties => ({
    padding: "4px 12px",
    background: activeTab === tab ? "#2a4a6b" : "transparent",
    color: activeTab === tab ? "#7eb8ff" : "#888",
    border: "1px solid #444",
    borderRadius: "4px",
    cursor: "pointer",
    fontSize: "12px",
  });

  return (
    <div>
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: "12px" }}>
        <h4 style={{ margin: 0, color: "#e0e0e0" }}>Routing Trends</h4>
        <div style={{ display: "flex", gap: "6px", alignItems: "center" }}>
          <button onClick={() => setActiveTab("cost")} style={tabStyle("cost")}>Cost</button>
          <button onClick={() => setActiveTab("quality")} style={tabStyle("quality")}>Quality</button>
          <button onClick={() => setActiveTab("latency")} style={tabStyle("latency")}>Latency</button>
          <select
            value={days}
            onChange={(e) => setDays(Number(e.target.value))}
            style={{
              padding: "4px 8px",
              background: "#1a1a2e",
              color: "#e0e0e0",
              border: "1px solid #555",
              borderRadius: "4px",
              fontSize: "12px",
              marginLeft: "8px",
            }}
          >
            <option value={7}>7 days</option>
            <option value={14}>14 days</option>
            <option value={30}>30 days</option>
          </select>
        </div>
      </div>

      {/* CSS Bar Chart */}
      <div style={{ background: "#1a1a2e", borderRadius: "8px", padding: "16px", border: "1px solid #333" }}>
        <div style={{ display: "flex", alignItems: "flex-end", height: "200px", gap: "2px", borderBottom: "1px solid #444" }}>
          {dates.map((date) => (
            <div
              key={date}
              style={{
                flex: 1,
                display: "flex",
                alignItems: "flex-end",
                gap: "1px",
                height: "100%",
              }}
            >
              {models.map((model, idx) => {
                const point = byDate[date]?.[model];
                if (!point) return <div key={model} style={{ flex: 1 }} />;
                const val = getValue(point);
                const height = maxVal > 0 ? (val / maxVal) * 100 : 0;
                return (
                  <div
                    key={model}
                    title={`${model} | ${date}\n${formatValue(val)} (${point.task_count} tasks)`}
                    style={{
                      flex: 1,
                      height: `${height}%`,
                      background: colors[idx % colors.length],
                      borderRadius: "2px 2px 0 0",
                      minWidth: "4px",
                      opacity: 0.8,
                    }}
                  />
                );
              })}
            </div>
          ))}
        </div>
        {/* Date labels (show first, middle, last) */}
        <div style={{ display: "flex", justifyContent: "space-between", marginTop: "4px" }}>
          {dates.length > 0 && <span style={{ color: "#666", fontSize: "10px" }}>{dates[0]}</span>}
          {dates.length > 2 && <span style={{ color: "#666", fontSize: "10px" }}>{dates[Math.floor(dates.length / 2)]}</span>}
          {dates.length > 1 && <span style={{ color: "#666", fontSize: "10px" }}>{dates[dates.length - 1]}</span>}
        </div>
        {/* Legend */}
        <div style={{ display: "flex", gap: "16px", marginTop: "8px" }}>
          {models.map((model, idx) => (
            <div key={model} style={{ display: "flex", alignItems: "center", gap: "4px" }}>
              <div style={{ width: "10px", height: "10px", borderRadius: "2px", background: colors[idx % colors.length] }} />
              <span style={{ color: "#aaa", fontSize: "11px" }}>{model}</span>
            </div>
          ))}
        </div>
      </div>
    </div>
  );
}
