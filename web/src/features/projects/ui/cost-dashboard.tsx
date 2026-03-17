import { useQuery } from "@tanstack/react-query";
import {
  getCostSummary,
  getCostsByDepartment,
  getCostsByModel,
  getShadowResults,
} from "@/shared/api/project-api";
import { projectQueryKeys } from "@/shared/api/project-query-keys";
import type {
  CostSummary,
  DepartmentCostEntry,
  ModelCostEntry,
  ShadowResult,
} from "@/shared/api/project-api";

// ---------------------------------------------------------------------------
// Props
// ---------------------------------------------------------------------------

interface CostDashboardProps {
  projectId: string;
}

// ---------------------------------------------------------------------------
// Color helpers
// ---------------------------------------------------------------------------

const DEPT_COLORS = [
  "var(--md-sys-color-primary, #6750a4)",
  "var(--md-sys-color-tertiary, #7d5260)",
  "#2196f3",
  "#4caf50",
  "#ff9800",
  "#9c27b0",
  "#00bcd4",
  "#f44336",
];

function deptColor(index: number): string {
  return DEPT_COLORS[index % DEPT_COLORS.length];
}

// ---------------------------------------------------------------------------
// Summary Cards
// ---------------------------------------------------------------------------

function CostSummaryCards({ data }: { data: CostSummary }) {
  // Estimate monthly projection from daily average
  const dailyAvg = data.total_tasks > 0 ? data.total_cost / Math.max(data.total_tasks / 3, 1) : 0;
  const monthlyProjection = dailyAvg * 30;

  const cards: { label: string; value: string; sub?: string }[] = [
    {
      label: "Total Cost",
      value: `$${data.total_cost.toFixed(2)}`,
    },
    {
      label: "Avg Cost / Task",
      value: `$${data.avg_cost_per_task.toFixed(4)}`,
    },
    {
      label: "Total Tasks",
      value: String(data.total_tasks),
    },
    {
      label: "Est. Monthly",
      value: `$${monthlyProjection.toFixed(2)}`,
      sub: "based on current rate",
    },
  ];

  return (
    <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fit, minmax(180px, 1fr))", gap: "12px", marginBottom: "16px" }}>
      {cards.map((c) => (
        <div
          key={c.label}
          className="section-card"
          style={{ padding: "14px 16px" }}
        >
          <div style={{ fontSize: "0.75rem", color: "var(--md-sys-color-on-surface-variant, #cac4d0)", marginBottom: "4px" }}>
            {c.label}
          </div>
          <div style={{ fontSize: "1.25rem", fontWeight: 600 }}>{c.value}</div>
          {c.sub ? (
            <div style={{ fontSize: "0.75rem", color: "var(--md-sys-color-on-surface-variant, #cac4d0)", marginTop: "2px" }}>
              {c.sub}
            </div>
          ) : null}
        </div>
      ))}
    </div>
  );
}

// ---------------------------------------------------------------------------
// Model Cost Bar Chart (SVG horizontal bars)
// ---------------------------------------------------------------------------

function ModelCostBarChart({ models }: { models: ModelCostEntry[] }) {
  if (models.length === 0) {
    return <p style={{ fontSize: "0.8125rem", color: "#94a3b8" }}>No model cost data.</p>;
  }

  const maxCost = Math.max(...models.map((m) => m.total_cost), 0.01);
  const barHeight = 28;
  const labelWidth = 140;
  const chartWidth = 400;
  const svgHeight = models.length * (barHeight + 8) + 8;

  return (
    <svg width="100%" viewBox={`0 0 ${labelWidth + chartWidth + 80} ${svgHeight}`} style={{ display: "block" }}>
      {models.map((m, i) => {
        const y = i * (barHeight + 8) + 4;
        const barW = (m.total_cost / maxCost) * chartWidth;
        return (
          <g key={m.model_name}>
            <text x={0} y={y + barHeight / 2 + 4} fontSize="12" fill="var(--md-sys-color-on-surface, #e6e0e9)">
              {m.model_name}
            </text>
            <rect
              x={labelWidth}
              y={y}
              width={Math.max(barW, 2)}
              height={barHeight}
              rx={4}
              fill={deptColor(i)}
              opacity={0.85}
            />
            <text
              x={labelWidth + Math.max(barW, 2) + 6}
              y={y + barHeight / 2 + 4}
              fontSize="11"
              fill="var(--md-sys-color-on-surface-variant, #cac4d0)"
            >
              ${m.total_cost.toFixed(4)} ({m.task_count} tasks)
            </text>
          </g>
        );
      })}
    </svg>
  );
}

// ---------------------------------------------------------------------------
// Department Cost Trend (SVG line chart)
// ---------------------------------------------------------------------------

function DepartmentCostTrend({ departments }: { departments: DepartmentCostEntry[] }) {
  if (departments.length === 0) {
    return <p style={{ fontSize: "0.8125rem", color: "#94a3b8" }}>No department cost data.</p>;
  }

  // Collect all unique dates across departments
  const allDates = Array.from(
    new Set(departments.flatMap((d) => d.daily_costs.map((dc) => dc.date))),
  ).sort();

  if (allDates.length < 2) {
    return <p style={{ fontSize: "0.8125rem", color: "#94a3b8" }}>Need at least 2 data points for trend.</p>;
  }

  const padding = { top: 20, right: 20, bottom: 30, left: 50 };
  const width = 560;
  const height = 200;
  const plotW = width - padding.left - padding.right;
  const plotH = height - padding.top - padding.bottom;

  // Max cost across all daily entries
  const maxCost = Math.max(
    ...departments.flatMap((d) => d.daily_costs.map((dc) => dc.cost)),
    0.01,
  );

  function xPos(dateIdx: number): number {
    return padding.left + (dateIdx / (allDates.length - 1)) * plotW;
  }
  function yPos(cost: number): number {
    return padding.top + plotH - (cost / maxCost) * plotH;
  }

  return (
    <svg width="100%" viewBox={`0 0 ${width} ${height}`} style={{ display: "block" }}>
      {/* X axis labels */}
      {allDates.map((d, i) => (
        <text
          key={d}
          x={xPos(i)}
          y={height - 4}
          fontSize="9"
          textAnchor="middle"
          fill="var(--md-sys-color-on-surface-variant, #cac4d0)"
        >
          {d.slice(5)}
        </text>
      ))}
      {/* Lines per department */}
      {departments.map((dept, di) => {
        const dateMap = new Map(dept.daily_costs.map((dc) => [dc.date, dc.cost]));
        const points = allDates.map((d, i) => ({
          x: xPos(i),
          y: yPos(dateMap.get(d) ?? 0),
        }));
        const pathD = points.map((p, i) => `${i === 0 ? "M" : "L"}${p.x},${p.y}`).join(" ");
        return (
          <g key={dept.department_name}>
            <path d={pathD} fill="none" stroke={deptColor(di)} strokeWidth={2} />
            {points.map((p, pi) => (
              <circle key={pi} cx={p.x} cy={p.y} r={3} fill={deptColor(di)} />
            ))}
            {/* Label at end */}
            {points.length > 0 ? (
              <text
                x={points[points.length - 1].x + 4}
                y={points[points.length - 1].y + 3}
                fontSize="9"
                fill={deptColor(di)}
              >
                {dept.department_name}
              </text>
            ) : null}
          </g>
        );
      })}
    </svg>
  );
}

// ---------------------------------------------------------------------------
// Cost vs Success Rate
// ---------------------------------------------------------------------------

function CostVsSuccessRate({ models }: { models: ModelCostEntry[] }) {
  const items = models.filter((m) => m.task_count > 0);
  if (items.length === 0) {
    return <p style={{ fontSize: "0.8125rem", color: "#94a3b8" }}>No data for cost vs success.</p>;
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: "8px" }}>
      <div style={{ display: "grid", gridTemplateColumns: "1fr 80px 80px 80px", gap: "8px", fontSize: "0.75rem", color: "var(--md-sys-color-on-surface-variant, #cac4d0)", padding: "0 4px" }}>
        <span>Model</span>
        <span style={{ textAlign: "right" }}>Cost</span>
        <span style={{ textAlign: "right" }}>Success %</span>
        <span style={{ textAlign: "right" }}>Tasks</span>
      </div>
      {items.map((m, i) => (
        <div
          key={m.model_name}
          style={{
            display: "grid",
            gridTemplateColumns: "1fr 80px 80px 80px",
            gap: "8px",
            padding: "8px 4px",
            borderRadius: "6px",
            background: "rgba(255,255,255,0.03)",
            fontSize: "0.8125rem",
          }}
        >
          <span style={{ display: "flex", alignItems: "center", gap: "6px" }}>
            <span style={{ width: 10, height: 10, borderRadius: "50%", background: deptColor(i), display: "inline-block", flexShrink: 0 }} />
            {m.model_name}
          </span>
          <span style={{ textAlign: "right" }}>${m.total_cost.toFixed(4)}</span>
          <span style={{ textAlign: "right", color: m.success_rate >= 80 ? "#4caf50" : m.success_rate >= 50 ? "#ff9800" : "#f44336" }}>
            {m.success_rate.toFixed(1)}%
          </span>
          <span style={{ textAlign: "right" }}>{m.task_count}</span>
        </div>
      ))}
    </div>
  );
}

// ---------------------------------------------------------------------------
// External vs Self Model Comparison (Phase D prep)
// ---------------------------------------------------------------------------

function ExternalVsSelfComparison({ shadowResults }: { shadowResults: ShadowResult[] }) {
  if (shadowResults.length === 0) {
    return (
      <div style={{ padding: "16px", textAlign: "center", color: "#94a3b8", fontSize: "0.8125rem" }}>
        No shadow mode data yet. Enable shadow mode to compare external vs self-hosted model performance.
      </div>
    );
  }

  // Group by shadow model
  const byModel = new Map<string, { total: number; totalQuality: number; totalPrimaryMs: number; totalShadowMs: number }>();
  for (const r of shadowResults) {
    const entry = byModel.get(r.shadow_model) ?? { total: 0, totalQuality: 0, totalPrimaryMs: 0, totalShadowMs: 0 };
    entry.total += 1;
    entry.totalQuality += r.quality_score;
    entry.totalPrimaryMs += r.primary_duration_ms;
    entry.totalShadowMs += r.shadow_duration_ms;
    byModel.set(r.shadow_model, entry);
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: "8px" }}>
      <div style={{ display: "grid", gridTemplateColumns: "1fr 100px 100px 80px", gap: "8px", fontSize: "0.75rem", color: "var(--md-sys-color-on-surface-variant, #cac4d0)", padding: "0 4px" }}>
        <span>Shadow Model</span>
        <span style={{ textAlign: "right" }}>Avg Quality</span>
        <span style={{ textAlign: "right" }}>Avg Latency</span>
        <span style={{ textAlign: "right" }}>Runs</span>
      </div>
      {Array.from(byModel.entries()).map(([model, stats]) => {
        const avgQuality = stats.totalQuality / stats.total;
        const avgShadowMs = stats.totalShadowMs / stats.total;
        return (
          <div
            key={model}
            style={{
              display: "grid",
              gridTemplateColumns: "1fr 100px 100px 80px",
              gap: "8px",
              padding: "8px 4px",
              borderRadius: "6px",
              background: "rgba(255,255,255,0.03)",
              fontSize: "0.8125rem",
            }}
          >
            <span>{model}</span>
            <span style={{ textAlign: "right", color: avgQuality >= 0.7 ? "#4caf50" : avgQuality >= 0.4 ? "#ff9800" : "#f44336" }}>
              {(avgQuality * 100).toFixed(1)}%
            </span>
            <span style={{ textAlign: "right" }}>{(avgShadowMs / 1000).toFixed(1)}s</span>
            <span style={{ textAlign: "right" }}>{stats.total}</span>
          </div>
        );
      })}
    </div>
  );
}

// ---------------------------------------------------------------------------
// Main Component
// ---------------------------------------------------------------------------

export function CostDashboard({ projectId }: CostDashboardProps) {
  const summaryQuery = useQuery({
    queryKey: projectQueryKeys.costs.summary(projectId),
    queryFn: () => getCostSummary(projectId),
    refetchInterval: 30_000,
  });

  const deptQuery = useQuery({
    queryKey: projectQueryKeys.costs.byDepartment(projectId),
    queryFn: () => getCostsByDepartment(projectId),
    refetchInterval: 30_000,
  });

  const modelQuery = useQuery({
    queryKey: projectQueryKeys.costs.byModel(projectId),
    queryFn: () => getCostsByModel(projectId),
    refetchInterval: 30_000,
  });

  const shadowQuery = useQuery({
    queryKey: projectQueryKeys.shadow.results(projectId),
    queryFn: () => getShadowResults(projectId),
    refetchInterval: 60_000,
  });

  const isLoading = summaryQuery.isLoading || deptQuery.isLoading || modelQuery.isLoading;
  const isError = summaryQuery.isError || deptQuery.isError || modelQuery.isError;

  if (isLoading) {
    return (
      <section className="section-card" style={{ padding: "20px", textAlign: "center", color: "#94a3b8" }}>
        Loading cost data...
      </section>
    );
  }

  if (isError || !summaryQuery.data) {
    return (
      <section className="section-card" style={{ padding: "20px", textAlign: "center", color: "#94a3b8" }}>
        Cost data unavailable. The cost API may not be connected yet.
      </section>
    );
  }

  return (
    <section style={{ display: "flex", flexDirection: "column", gap: "16px" }}>
      {/* Summary Cards */}
      <CostSummaryCards data={summaryQuery.data} />

      {/* Model Cost Bar Chart */}
      <div className="section-card" style={{ padding: "16px" }}>
        <h4 style={{ margin: "0 0 12px 0", fontSize: "0.875rem" }}>Cost by Model</h4>
        <ModelCostBarChart models={modelQuery.data?.models ?? []} />
      </div>

      {/* Department Cost Trend */}
      <div className="section-card" style={{ padding: "16px" }}>
        <h4 style={{ margin: "0 0 12px 0", fontSize: "0.875rem" }}>Department Cost Trend</h4>
        <DepartmentCostTrend departments={deptQuery.data?.departments ?? []} />
      </div>

      {/* Cost vs Success Rate */}
      <div className="section-card" style={{ padding: "16px" }}>
        <h4 style={{ margin: "0 0 12px 0", fontSize: "0.875rem" }}>Cost vs Success Rate</h4>
        <CostVsSuccessRate models={modelQuery.data?.models ?? []} />
      </div>

      {/* External vs Self Model Comparison (Phase D) */}
      <div className="section-card" style={{ padding: "16px" }}>
        <h4 style={{ margin: "0 0 12px 0", fontSize: "0.875rem" }}>External vs Self-Hosted Model</h4>
        <ExternalVsSelfComparison shadowResults={shadowQuery.data?.results ?? []} />
      </div>
    </section>
  );
}
