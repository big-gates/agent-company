import { useQuery, useMutation, useQueryClient } from "@tanstack/react-query";
import {
  listHealthReports,
  generateHealthReport,
} from "@/shared/api/project-api";
import { projectQueryKeys } from "@/shared/api/project-query-keys";
import type { HealthReport, TrendComparison } from "@/shared/types/project-types";

interface HealthReportPanelProps {
  projectId: string;
}

function trendArrow(dir: TrendComparison["tasks_direction"]): string {
  if (dir === "up") return "\u2191";
  if (dir === "down") return "\u2193";
  return "\u2192";
}

function trendColor(dir: TrendComparison["tasks_direction"], positive: boolean): string {
  if (dir === "up") return positive ? "#059669" : "#dc2626";
  if (dir === "down") return positive ? "#dc2626" : "#059669";
  return "#6b7280";
}

export function HealthReportPanel({ projectId }: HealthReportPanelProps) {
  const queryClient = useQueryClient();

  const reportsQuery = useQuery({
    queryKey: projectQueryKeys.healthReports.all(projectId),
    queryFn: () => listHealthReports(projectId, 5),
  });

  const generateMutation = useMutation({
    mutationFn: () => generateHealthReport(projectId),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: projectQueryKeys.healthReports.all(projectId),
      });
    },
  });

  const reports = reportsQuery.data?.reports ?? [];
  const latest = reports[0] as HealthReport | undefined;

  return (
    <div style={{ border: "1px solid #e5e7eb", borderRadius: 8, padding: 16 }}>
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          marginBottom: 12,
        }}
      >
        <h3 style={{ margin: 0, fontSize: 16, fontWeight: 600 }}>
          Health Report
        </h3>
        <button
          onClick={() => generateMutation.mutate()}
          disabled={generateMutation.isPending}
          style={{
            padding: "4px 12px",
            fontSize: 12,
            borderRadius: 4,
            border: "1px solid #6366f1",
            background: "#6366f1",
            color: "#fff",
            cursor: "pointer",
          }}
        >
          {generateMutation.isPending ? "Generating..." : "Generate Report"}
        </button>
      </div>

      {reportsQuery.isLoading && (
        <p style={{ fontSize: 13 }}>Loading reports...</p>
      )}

      {!latest && !reportsQuery.isLoading && (
        <p style={{ fontSize: 13, color: "#6b7280" }}>
          No health reports yet. Generate one to see project health snapshot.
        </p>
      )}

      {latest && (
        <>
          {/* Metrics cards */}
          <div
            style={{
              display: "grid",
              gridTemplateColumns: "repeat(4, 1fr)",
              gap: 8,
              marginBottom: 12,
            }}
          >
            <MetricCard label="Total Tasks" value={latest.metrics.total_tasks} />
            <MetricCard
              label="Success Rate"
              value={`${latest.metrics.success_rate.toFixed(1)}%`}
            />
            <MetricCard
              label="Avg Duration"
              value={`${latest.metrics.avg_duration_sec.toFixed(0)}s`}
            />
            <MetricCard
              label="Active Alerts"
              value={latest.active_alerts_count}
              highlight={latest.active_alerts_count > 0}
            />
          </div>

          {/* Trends */}
          <div style={{ marginBottom: 12 }}>
            <div
              style={{ fontSize: 13, fontWeight: 600, marginBottom: 6 }}
            >
              Trends (this week vs last week)
            </div>
            <div style={{ display: "flex", gap: 16, fontSize: 12 }}>
              <TrendItem
                label="Tasks"
                current={latest.trends.current_period_tasks}
                previous={latest.trends.previous_period_tasks}
                direction={latest.trends.tasks_direction}
                positive
              />
              <TrendItem
                label="Success"
                current={`${latest.trends.current_success_rate.toFixed(1)}%`}
                previous={`${latest.trends.previous_success_rate.toFixed(1)}%`}
                direction={latest.trends.success_direction}
                positive
              />
              <TrendItem
                label="Duration"
                current={`${latest.trends.current_avg_duration.toFixed(0)}s`}
                previous={`${latest.trends.previous_avg_duration.toFixed(0)}s`}
                direction={latest.trends.duration_direction}
                positive={false}
              />
            </div>
          </div>

          {/* Top agents */}
          {latest.top_agents.length > 0 && (
            <div style={{ marginBottom: 12 }}>
              <div style={{ fontSize: 13, fontWeight: 600, marginBottom: 4 }}>
                Top Agents
              </div>
              <table style={{ width: "100%", fontSize: 12, borderCollapse: "collapse" }}>
                <thead>
                  <tr style={{ borderBottom: "1px solid #e5e7eb" }}>
                    <th style={{ textAlign: "left", padding: "4px 8px" }}>Agent</th>
                    <th style={{ textAlign: "right", padding: "4px 8px" }}>Success Rate</th>
                    <th style={{ textAlign: "right", padding: "4px 8px" }}>Tasks</th>
                  </tr>
                </thead>
                <tbody>
                  {latest.top_agents.map((a, i) => (
                    <tr key={i} style={{ borderBottom: "1px solid #f3f4f6" }}>
                      <td style={{ padding: "4px 8px" }}>{a.agent_id}</td>
                      <td style={{ textAlign: "right", padding: "4px 8px" }}>
                        {a.success_rate.toFixed(1)}%
                      </td>
                      <td style={{ textAlign: "right", padding: "4px 8px" }}>
                        {a.total_tasks}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}

          {/* Problematic categories */}
          {latest.problematic_categories.length > 0 && (
            <div style={{ marginBottom: 12 }}>
              <div style={{ fontSize: 13, fontWeight: 600, marginBottom: 4 }}>
                Problem Areas
              </div>
              {latest.problematic_categories.map((cat, i) => (
                <div
                  key={i}
                  style={{
                    padding: 6,
                    marginBottom: 4,
                    background: "#fef2f2",
                    border: "1px solid #fecaca",
                    borderRadius: 4,
                    fontSize: 12,
                  }}
                >
                  <span style={{ fontWeight: 500 }}>{cat.category}</span>:{" "}
                  {cat.issue}
                </div>
              ))}
            </div>
          )}

          {/* Recommendations */}
          {latest.recommendations.length > 0 && (
            <div>
              <div style={{ fontSize: 13, fontWeight: 600, marginBottom: 4 }}>
                Recommendations
              </div>
              <ul style={{ margin: 0, paddingLeft: 18, fontSize: 12 }}>
                {latest.recommendations.map((rec, i) => (
                  <li key={i} style={{ marginBottom: 4 }}>
                    {rec}
                  </li>
                ))}
              </ul>
            </div>
          )}

          {/* Generated at */}
          <div style={{ fontSize: 11, color: "#9ca3af", marginTop: 8 }}>
            Generated: {new Date(latest.generated_at).toLocaleString()}
            {reports.length > 1 && ` \u00b7 ${reports.length} reports total`}
          </div>
        </>
      )}
    </div>
  );
}

// ---------------------------------------------------------------------------
// Helper components
// ---------------------------------------------------------------------------

function MetricCard({
  label,
  value,
  highlight,
}: {
  label: string;
  value: string | number;
  highlight?: boolean;
}) {
  return (
    <div
      style={{
        padding: 8,
        background: highlight ? "#fef2f2" : "#f9fafb",
        borderRadius: 6,
        textAlign: "center",
      }}
    >
      <div style={{ fontSize: 18, fontWeight: 700, color: highlight ? "#dc2626" : "#111" }}>
        {value}
      </div>
      <div style={{ fontSize: 11, color: "#6b7280" }}>{label}</div>
    </div>
  );
}

function TrendItem({
  label,
  current,
  previous,
  direction,
  positive,
}: {
  label: string;
  current: string | number;
  previous: string | number;
  direction: TrendComparison["tasks_direction"];
  positive: boolean;
}) {
  return (
    <div>
      <span style={{ color: "#6b7280" }}>{label}: </span>
      <span style={{ fontWeight: 500 }}>{current}</span>
      <span style={{ color: trendColor(direction, positive), marginLeft: 4 }}>
        {trendArrow(direction)}
      </span>
      <span style={{ color: "#9ca3af", marginLeft: 4, fontSize: 11 }}>
        (was {previous})
      </span>
    </div>
  );
}
