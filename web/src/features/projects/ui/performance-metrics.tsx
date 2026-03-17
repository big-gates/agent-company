import { useQuery } from "@tanstack/react-query";
import { getDashboardSummary, getCostsByModel } from "@/shared/api/project-api";
import { projectQueryKeys } from "@/shared/api/project-query-keys";
import type { ModelCostEntry } from "@/shared/api/project-api";
import type { DepartmentOverview } from "@/shared/types/project-types";

// ---------------------------------------------------------------------------
// Props
// ---------------------------------------------------------------------------

interface PerformanceMetricsProps {
  projectId: string;
}

// ---------------------------------------------------------------------------
// Agent Performance Table
// ---------------------------------------------------------------------------

interface AgentPerfRow {
  name: string;
  agentType: string;
  status: string;
  tasksCompletedToday: number;
  currentTask: string | null;
}

function extractAgentPerf(departments: DepartmentOverview[]): AgentPerfRow[] {
  const rows: AgentPerfRow[] = [];
  for (const dept of departments) {
    for (const agent of dept.agents) {
      rows.push({
        name: agent.name,
        agentType: agent.agent_type,
        status: agent.status,
        tasksCompletedToday: agent.tasks_completed_today,
        currentTask: agent.current_task,
      });
    }
  }
  return rows;
}

function rateColor(rate: number): string {
  if (rate >= 80) return "#4caf50";
  if (rate >= 50) return "#ff9800";
  return "#f44336";
}

const headerStyle: React.CSSProperties = {
  fontSize: "0.75rem",
  color: "var(--md-sys-color-on-surface-variant, #cac4d0)",
  padding: "6px 8px",
  textAlign: "left",
  borderBottom: "1px solid rgba(255,255,255,0.08)",
};

const cellStyle: React.CSSProperties = {
  fontSize: "0.8125rem",
  padding: "8px",
  borderBottom: "1px solid rgba(255,255,255,0.04)",
};

const STATUS_DOT_COLORS: Record<string, string> = {
  idle: "#9e9e9e",
  working: "#4caf50",
  error: "#f44336",
};

function AgentPerformanceTable({ agents }: { agents: AgentPerfRow[] }) {
  if (agents.length === 0) {
    return <p style={{ fontSize: "0.8125rem", color: "#94a3b8" }}>No agent data available.</p>;
  }

  return (
    <div style={{ overflowX: "auto" }}>
      <table style={{ width: "100%", borderCollapse: "collapse" }}>
        <thead>
          <tr>
            <th style={headerStyle}>Agent</th>
            <th style={headerStyle}>Type</th>
            <th style={headerStyle}>Status</th>
            <th style={{ ...headerStyle, textAlign: "right" }}>Completed Today</th>
            <th style={headerStyle}>Current Task</th>
          </tr>
        </thead>
        <tbody>
          {agents.map((a) => (
            <tr key={`${a.name}-${a.agentType}`}>
              <td style={cellStyle}>{a.name}</td>
              <td style={cellStyle}>{a.agentType}</td>
              <td style={cellStyle}>
                <span style={{ display: "inline-flex", alignItems: "center", gap: "6px" }}>
                  <span style={{ width: 8, height: 8, borderRadius: "50%", background: STATUS_DOT_COLORS[a.status] ?? "#9e9e9e", display: "inline-block" }} />
                  {a.status}
                </span>
              </td>
              <td style={{ ...cellStyle, textAlign: "right" }}>{a.tasksCompletedToday}</td>
              <td style={{ ...cellStyle, fontSize: "0.75rem", color: "var(--md-sys-color-on-surface-variant, #cac4d0)" }}>
                {a.currentTask ?? "-"}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

// ---------------------------------------------------------------------------
// Model Performance Comparison
// ---------------------------------------------------------------------------

function ModelPerformanceTable({ models }: { models: ModelCostEntry[] }) {
  if (models.length === 0) {
    return <p style={{ fontSize: "0.8125rem", color: "#94a3b8" }}>No model data available.</p>;
  }

  return (
    <div style={{ overflowX: "auto" }}>
      <table style={{ width: "100%", borderCollapse: "collapse" }}>
        <thead>
          <tr>
            <th style={headerStyle}>Model</th>
            <th style={{ ...headerStyle, textAlign: "right" }}>Success Rate</th>
            <th style={{ ...headerStyle, textAlign: "right" }}>Avg Latency</th>
            <th style={{ ...headerStyle, textAlign: "right" }}>Cost/Task</th>
            <th style={{ ...headerStyle, textAlign: "right" }}>Tasks</th>
          </tr>
        </thead>
        <tbody>
          {models.map((m) => {
            const costPerTask = m.task_count > 0 ? m.total_cost / m.task_count : 0;
            return (
              <tr key={m.model_name}>
                <td style={cellStyle}>{m.model_name}</td>
                <td style={{ ...cellStyle, textAlign: "right", color: rateColor(m.success_rate) }}>
                  {m.success_rate.toFixed(1)}%
                </td>
                <td style={{ ...cellStyle, textAlign: "right" }}>
                  {m.avg_latency_ms > 0 ? `${m.avg_latency_ms.toFixed(0)}ms` : "-"}
                </td>
                <td style={{ ...cellStyle, textAlign: "right" }}>
                  ${costPerTask.toFixed(4)}
                </td>
                <td style={{ ...cellStyle, textAlign: "right" }}>{m.task_count}</td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}

// ---------------------------------------------------------------------------
// Task Category Distribution (bar chart)
// ---------------------------------------------------------------------------

interface CategoryCount {
  category: string;
  count: number;
}

function categoryLabel(cat: DepartmentOverview["category"]): string {
  if (typeof cat === "string") return cat;
  return (cat as { custom: string }).custom;
}

function extractCategories(departments: DepartmentOverview[]): CategoryCount[] {
  const map = new Map<string, number>();
  for (const dept of departments) {
    const cat = categoryLabel(dept.category);
    const total = dept.agents.reduce((sum, a) => sum + a.tasks_completed_today, 0);
    map.set(cat, (map.get(cat) ?? 0) + (total > 0 ? total : 1));
  }
  return Array.from(map.entries())
    .map(([category, count]) => ({ category, count }))
    .sort((a, b) => b.count - a.count);
}

function TaskCategoryBars({ categories }: { categories: CategoryCount[] }) {
  if (categories.length === 0) {
    return <p style={{ fontSize: "0.8125rem", color: "#94a3b8" }}>No task category data.</p>;
  }

  const maxCount = Math.max(...categories.map((c) => c.count), 1);

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: "8px" }}>
      {categories.map((c) => (
        <div key={c.category}>
          <div style={{ display: "flex", justifyContent: "space-between", fontSize: "0.8125rem", marginBottom: "3px" }}>
            <span>{c.category}</span>
            <span style={{ color: "var(--md-sys-color-on-surface-variant, #cac4d0)" }}>{c.count}</span>
          </div>
          <div style={{ height: "8px", borderRadius: "4px", background: "rgba(255,255,255,0.06)", overflow: "hidden" }}>
            <div
              style={{
                height: "100%",
                width: `${(c.count / maxCount) * 100}%`,
                borderRadius: "4px",
                background: "var(--md-sys-color-primary, #6750a4)",
                transition: "width 0.3s ease",
              }}
            />
          </div>
        </div>
      ))}
    </div>
  );
}

// ---------------------------------------------------------------------------
// Main Component
// ---------------------------------------------------------------------------

export function PerformanceMetrics({ projectId }: PerformanceMetricsProps) {
  const summaryQuery = useQuery({
    queryKey: projectQueryKeys.dashboard.summary(projectId),
    queryFn: () => getDashboardSummary(projectId),
    refetchInterval: 30_000,
  });

  const modelQuery = useQuery({
    queryKey: projectQueryKeys.costs.byModel(projectId),
    queryFn: () => getCostsByModel(projectId),
    refetchInterval: 30_000,
  });

  const departments = summaryQuery.data?.departments ?? [];
  const agents = extractAgentPerf(departments);
  const categories = extractCategories(departments);
  const models = modelQuery.data?.models ?? [];

  if (summaryQuery.isLoading) {
    return (
      <section className="section-card" style={{ padding: "20px", textAlign: "center", color: "#94a3b8" }}>
        Loading performance data...
      </section>
    );
  }

  return (
    <section style={{ display: "flex", flexDirection: "column", gap: "16px" }}>
      {/* Agent Performance */}
      <div className="section-card" style={{ padding: "16px" }}>
        <h4 style={{ margin: "0 0 12px 0", fontSize: "0.875rem" }}>Agent Performance</h4>
        <AgentPerformanceTable agents={agents} />
      </div>

      {/* Model Performance */}
      <div className="section-card" style={{ padding: "16px" }}>
        <h4 style={{ margin: "0 0 12px 0", fontSize: "0.875rem" }}>Model Performance Comparison</h4>
        <ModelPerformanceTable models={models} />
      </div>

      {/* Task Category Distribution */}
      <div className="section-card" style={{ padding: "16px" }}>
        <h4 style={{ margin: "0 0 12px 0", fontSize: "0.875rem" }}>Task Category Distribution</h4>
        <TaskCategoryBars categories={categories} />
      </div>
    </section>
  );
}
