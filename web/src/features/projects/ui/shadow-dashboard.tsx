import { useQuery, useMutation, useQueryClient } from "@tanstack/react-query";
import {
  getShadowResults,
  getShadowStats,
  getShadowRecommendations,
  applyShadowRecommendation,
  dismissShadowRecommendation,
  getProject,
  updateProject,
} from "@/shared/api/project-api";
import type {
  ShadowResult,
  ShadowModelStat,
  RoutingRecommendation,
} from "@/shared/api/project-api";
import { projectQueryKeys } from "@/shared/api/project-query-keys";

interface ShadowDashboardProps {
  projectId: string;
}

function QualityTrendChart({ results }: { results: ShadowResult[] }) {
  if (results.length === 0) return null;

  const sorted = [...results].sort(
    (a, b) => new Date(a.timestamp).getTime() - new Date(b.timestamp).getTime(),
  );

  const width = 600;
  const height = 200;
  const padding = { top: 20, right: 20, bottom: 30, left: 40 };
  const chartW = width - padding.left - padding.right;
  const chartH = height - padding.top - padding.bottom;

  const models = [...new Set(sorted.map((r) => r.shadow_model))];
  const colors = ["#7eb8ff", "#ff7eb8", "#7effab", "#ffeb7e", "#b87eff"];

  const points = (model: string) =>
    sorted
      .filter((r) => r.shadow_model === model)
      .map((r, i, arr) => {
        const x = padding.left + (i / Math.max(arr.length - 1, 1)) * chartW;
        const y = padding.top + (1 - r.quality_score) * chartH;
        return `${x},${y}`;
      })
      .join(" ");

  return (
    <svg width={width} height={height} style={{ display: "block" }}>
      {/* Grid lines */}
      {[0, 0.25, 0.5, 0.75, 1].map((v) => {
        const y = padding.top + (1 - v) * chartH;
        return (
          <g key={v}>
            <line
              x1={padding.left}
              y1={y}
              x2={width - padding.right}
              y2={y}
              stroke="#333"
              strokeDasharray="3,3"
            />
            <text x={padding.left - 5} y={y + 4} textAnchor="end" fill="#888" fontSize={10}>
              {v.toFixed(2)}
            </text>
          </g>
        );
      })}
      {/* Lines */}
      {models.map((model, idx) => (
        <polyline
          key={model}
          points={points(model)}
          fill="none"
          stroke={colors[idx % colors.length]}
          strokeWidth={2}
        />
      ))}
      {/* Legend */}
      {models.map((model, idx) => (
        <g key={`legend-${model}`} transform={`translate(${padding.left + idx * 120}, ${height - 8})`}>
          <rect width={10} height={10} fill={colors[idx % colors.length]} rx={2} />
          <text x={14} y={9} fill="#aaa" fontSize={10}>
            {model}
          </text>
        </g>
      ))}
    </svg>
  );
}

function LatencyComparisonChart({ results }: { results: ShadowResult[] }) {
  if (results.length === 0) return null;

  const avgPrimary =
    results.reduce((s, r) => s + r.primary_duration_ms, 0) / results.length;
  const avgShadow =
    results.reduce((s, r) => s + r.shadow_duration_ms, 0) / results.length;
  const maxVal = Math.max(avgPrimary, avgShadow, 1);

  const barW = 80;
  const width = 300;
  const height = 120;

  return (
    <svg width={width} height={height} style={{ display: "block" }}>
      <rect
        x={50}
        y={20}
        width={(avgPrimary / maxVal) * (width - 100)}
        height={barW / 3}
        fill="#7eb8ff"
        rx={4}
      />
      <text x={45} y={35} textAnchor="end" fill="#aaa" fontSize={11}>
        Primary
      </text>
      <text
        x={55 + (avgPrimary / maxVal) * (width - 100)}
        y={35}
        fill="#ccc"
        fontSize={11}
      >
        {Math.round(avgPrimary)}ms
      </text>

      <rect
        x={50}
        y={60}
        width={(avgShadow / maxVal) * (width - 100)}
        height={barW / 3}
        fill="#ff7eb8"
        rx={4}
      />
      <text x={45} y={75} textAnchor="end" fill="#aaa" fontSize={11}>
        Shadow
      </text>
      <text
        x={55 + (avgShadow / maxVal) * (width - 100)}
        y={75}
        fill="#ccc"
        fontSize={11}
      >
        {Math.round(avgShadow)}ms
      </text>
    </svg>
  );
}

function ModelStatsCards({ stats }: { stats: ShadowModelStat[] }) {
  if (stats.length === 0) return null;
  return (
    <div style={{ display: "flex", gap: "12px", flexWrap: "wrap" }}>
      {stats.map((s) => (
        <div
          key={s.model}
          style={{
            background: "#1a1a2e",
            border: "1px solid #333",
            borderRadius: "8px",
            padding: "12px 16px",
            minWidth: "160px",
          }}
        >
          <div style={{ color: "#aaa", fontSize: "11px", marginBottom: "4px" }}>
            {s.model}
          </div>
          <div style={{ display: "flex", gap: "16px", fontSize: "13px" }}>
            <div>
              <span style={{ color: "#888" }}>Quality: </span>
              <span style={{ color: s.avg_quality >= 0.7 ? "#7effab" : "#ff6b6b" }}>
                {s.avg_quality.toFixed(2)}
              </span>
            </div>
            <div>
              <span style={{ color: "#888" }}>Latency: </span>
              <span style={{ color: "#d0d0d0" }}>{Math.round(s.avg_latency_ms)}ms</span>
            </div>
            <div>
              <span style={{ color: "#888" }}>Runs: </span>
              <span style={{ color: "#d0d0d0" }}>{s.count}</span>
            </div>
          </div>
        </div>
      ))}
    </div>
  );
}

function RecommendationsPanel({ projectId }: { projectId: string }) {
  const queryClient = useQueryClient();
  const { data } = useQuery({
    queryKey: projectQueryKeys.shadow.recommendations(projectId),
    queryFn: () => getShadowRecommendations(projectId),
    refetchInterval: 60000,
  });

  const applyMutation = useMutation({
    mutationFn: (recId: string) => applyShadowRecommendation(projectId, recId),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: projectQueryKeys.shadow.recommendations(projectId) });
      queryClient.invalidateQueries({ queryKey: projectQueryKeys.modelRouting.all(projectId) });
    },
  });

  const dismissMutation = useMutation({
    mutationFn: (recId: string) => dismissShadowRecommendation(projectId, recId),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: projectQueryKeys.shadow.recommendations(projectId) });
    },
  });

  const recs = data?.recommendations ?? [];
  const pendingRecs = recs.filter((r: RoutingRecommendation) => r.status === "Pending");

  if (recs.length === 0) return null;

  return (
    <div>
      <h5 style={{ margin: "0 0 8px", color: "#aaa", fontSize: "12px", display: "flex", alignItems: "center", gap: "8px" }}>
        Routing Recommendations
        {pendingRecs.length > 0 && (
          <span
            style={{
              background: "#7eb8ff",
              color: "#000",
              borderRadius: "10px",
              padding: "1px 8px",
              fontSize: "11px",
              fontWeight: 700,
            }}
          >
            {pendingRecs.length}
          </span>
        )}
      </h5>
      <div style={{ display: "flex", flexDirection: "column", gap: "8px" }}>
        {recs.map((rec: RoutingRecommendation) => (
          <div
            key={rec.id}
            style={{
              background: "#1a1a2e",
              border: `1px solid ${rec.status === "Pending" ? "#444" : "#333"}`,
              borderRadius: "8px",
              padding: "12px 16px",
              opacity: rec.status === "Pending" ? 1 : 0.6,
            }}
          >
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: "8px" }}>
              <div style={{ fontSize: "13px", color: "#d0d0d0" }}>
                <span style={{ color: "#888" }}>{rec.category}:</span>{" "}
                <span style={{ color: "#ff7eb8" }}>{rec.current_primary}</span>
                {" → "}
                <span style={{ color: "#7effab" }}>{rec.recommended_model}</span>
              </div>
              <div style={{ display: "flex", gap: "6px", alignItems: "center" }}>
                {rec.status === "Pending" ? (
                  <>
                    <button
                      onClick={() => applyMutation.mutate(rec.id)}
                      disabled={applyMutation.isPending}
                      style={{
                        background: "#1b4332",
                        color: "#7effab",
                        border: "1px solid #2d6a4f",
                        borderRadius: "4px",
                        padding: "3px 10px",
                        fontSize: "11px",
                        cursor: "pointer",
                      }}
                    >
                      Apply
                    </button>
                    <button
                      onClick={() => dismissMutation.mutate(rec.id)}
                      disabled={dismissMutation.isPending}
                      style={{
                        background: "#2a2a2a",
                        color: "#888",
                        border: "1px solid #444",
                        borderRadius: "4px",
                        padding: "3px 10px",
                        fontSize: "11px",
                        cursor: "pointer",
                      }}
                    >
                      Dismiss
                    </button>
                  </>
                ) : (
                  <span style={{ fontSize: "11px", color: rec.status === "Applied" ? "#7effab" : "#666" }}>
                    {rec.status}
                  </span>
                )}
              </div>
            </div>
            <div style={{ display: "flex", gap: "16px", fontSize: "11px", color: "#888" }}>
              <span>Confidence: <span style={{ color: "#d0d0d0" }}>{(rec.confidence * 100).toFixed(0)}%</span></span>
              <span>Win rate: <span style={{ color: "#d0d0d0" }}>{(rec.evidence.win_rate * 100).toFixed(0)}%</span></span>
              <span>Samples: <span style={{ color: "#d0d0d0" }}>{rec.evidence.sample_count}</span></span>
              <span>Quality delta: <span style={{ color: rec.evidence.quality_delta > 0 ? "#7effab" : "#ff6b6b" }}>{rec.evidence.quality_delta > 0 ? "+" : ""}{rec.evidence.quality_delta.toFixed(3)}</span></span>
            </div>
            {/* Confidence bar */}
            <div style={{ marginTop: "6px", height: "3px", background: "#333", borderRadius: "2px" }}>
              <div
                style={{
                  height: "100%",
                  width: `${rec.confidence * 100}%`,
                  background: rec.confidence >= 0.7 ? "#7effab" : "#ffeb7e",
                  borderRadius: "2px",
                }}
              />
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}

export function ShadowDashboard({ projectId }: ShadowDashboardProps) {
  const queryClient = useQueryClient();

  const projectQuery = useQuery({
    queryKey: projectQueryKeys.projects.detail(projectId),
    queryFn: () => getProject(projectId),
  });

  const sampleRateMutation = useMutation({
    mutationFn: (rate: number) => {
      const current = projectQuery.data?.settings?.shadow_mode;
      if (!current) return Promise.resolve(null);
      return updateProject(projectId, {
        settings: {
          shadow_mode: { ...current, sample_rate: rate },
        },
      } as Record<string, unknown>);
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: projectQueryKeys.projects.detail(projectId) });
    },
  });

  const { data, isLoading } = useQuery({
    queryKey: projectQueryKeys.shadow.results(projectId),
    queryFn: () => getShadowResults(projectId),
    refetchInterval: 30000,
  });

  const { data: statsData } = useQuery({
    queryKey: projectQueryKeys.shadow.stats(projectId),
    queryFn: () => getShadowStats(projectId),
    refetchInterval: 30000,
  });

  const results = data?.results ?? [];
  const avgQuality =
    results.length > 0
      ? results.reduce((s, r) => s + r.quality_score, 0) / results.length
      : 0;
  const avgPrimaryLatency =
    results.length > 0
      ? results.reduce((s, r) => s + r.primary_duration_ms, 0) / results.length
      : 0;
  const avgShadowLatency =
    results.length > 0
      ? results.reduce((s, r) => s + r.shadow_duration_ms, 0) / results.length
      : 0;
  const isReady = avgQuality >= 0.7 && avgShadowLatency < 2 * avgPrimaryLatency && results.length > 0;

  if (isLoading) {
    return <div style={{ color: "#888", padding: "12px" }}>Loading shadow results...</div>;
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: "16px" }}>
      {/* Readiness badge */}
      <div style={{ display: "flex", alignItems: "center", gap: "12px" }}>
        <span
          style={{
            padding: "4px 12px",
            borderRadius: "12px",
            fontSize: "12px",
            fontWeight: 600,
            background: isReady ? "#1b4332" : "#4a1c1c",
            color: isReady ? "#7effab" : "#ff6b6b",
            border: `1px solid ${isReady ? "#2d6a4f" : "#6b2c2c"}`,
          }}
        >
          {isReady ? "Production Ready" : "Not Ready"}
        </span>
        <span style={{ color: "#888", fontSize: "12px" }}>
          {results.length} shadow runs | Avg quality: {avgQuality.toFixed(2)}
        </span>
      </div>

      {/* Sample Rate Control */}
      <div style={{ display: "flex", alignItems: "center", gap: "12px" }}>
        <label style={{ color: "#aaa", fontSize: "12px", minWidth: "100px" }}>
          Shadow Sample Rate: {((projectQuery.data?.settings?.shadow_mode?.sample_rate ?? 0.1) * 100).toFixed(0)}%
        </label>
        <input
          type="range"
          min="0"
          max="1"
          step="0.05"
          value={projectQuery.data?.settings?.shadow_mode?.sample_rate ?? 0.1}
          onChange={(e) => sampleRateMutation.mutate(parseFloat(e.target.value))}
          style={{ width: "200px" }}
        />
        <span style={{ color: "#888", fontSize: "11px" }}>
          {((projectQuery.data?.settings?.shadow_mode?.sample_rate ?? 0.1) * 100).toFixed(0)}% of tasks
        </span>
      </div>

      {results.length === 0 ? (
        <div style={{ color: "#666", padding: "16px", textAlign: "center" }}>
          No shadow results yet. Enable shadow mode in model routing to start comparing models.
        </div>
      ) : (
        <>
          {/* Charts */}
          <div style={{ display: "flex", gap: "24px", flexWrap: "wrap" }}>
            <div>
              <h5 style={{ margin: "0 0 8px", color: "#aaa", fontSize: "12px" }}>
                Quality Score Trend
              </h5>
              <QualityTrendChart results={results} />
            </div>
            <div>
              <h5 style={{ margin: "0 0 8px", color: "#aaa", fontSize: "12px" }}>
                Avg Latency Comparison
              </h5>
              <LatencyComparisonChart results={results} />
            </div>
          </div>

          {/* Recommendations */}
          <RecommendationsPanel projectId={projectId} />

          {/* Model stats */}
          {statsData && statsData.by_model.length > 0 && (
            <div>
              <h5 style={{ margin: "0 0 8px", color: "#aaa", fontSize: "12px" }}>
                Model Performance Stats
              </h5>
              <ModelStatsCards stats={statsData.by_model} />
            </div>
          )}

          {/* Recent results table */}
          <div>
            <h5 style={{ margin: "0 0 8px", color: "#aaa", fontSize: "12px" }}>
              Recent Shadow Results
            </h5>
            <div style={{ overflowX: "auto" }}>
              <table
                style={{
                  width: "100%",
                  borderCollapse: "collapse",
                  fontSize: "12px",
                  color: "#d0d0d0",
                }}
              >
                <thead>
                  <tr style={{ borderBottom: "1px solid #444" }}>
                    <th style={{ textAlign: "left", padding: "6px" }}>Task</th>
                    <th style={{ textAlign: "left", padding: "6px" }}>Primary</th>
                    <th style={{ textAlign: "left", padding: "6px" }}>Shadow</th>
                    <th style={{ textAlign: "right", padding: "6px" }}>Quality</th>
                    <th style={{ textAlign: "right", padding: "6px" }}>Primary ms</th>
                    <th style={{ textAlign: "right", padding: "6px" }}>Shadow ms</th>
                    <th style={{ textAlign: "right", padding: "6px" }}>Time</th>
                  </tr>
                </thead>
                <tbody>
                  {results.slice(0, 20).map((r) => (
                    <tr key={r.task_id + r.timestamp} style={{ borderBottom: "1px solid #333" }}>
                      <td
                        style={{
                          padding: "6px",
                          maxWidth: "120px",
                          overflow: "hidden",
                          textOverflow: "ellipsis",
                          whiteSpace: "nowrap",
                        }}
                      >
                        {r.task_id}
                      </td>
                      <td style={{ padding: "6px" }}>{r.primary_model}</td>
                      <td style={{ padding: "6px" }}>{r.shadow_model}</td>
                      <td
                        style={{
                          padding: "6px",
                          textAlign: "right",
                          color: r.quality_score >= 0.7 ? "#7effab" : "#ff6b6b",
                        }}
                      >
                        {r.quality_score.toFixed(2)}
                      </td>
                      <td style={{ padding: "6px", textAlign: "right" }}>
                        {r.primary_duration_ms}
                      </td>
                      <td style={{ padding: "6px", textAlign: "right" }}>
                        {r.shadow_duration_ms}
                      </td>
                      <td style={{ padding: "6px", textAlign: "right", color: "#888" }}>
                        {new Date(r.timestamp).toLocaleTimeString()}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </div>
        </>
      )}
    </div>
  );
}
