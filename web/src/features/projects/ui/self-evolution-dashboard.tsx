import { useQuery } from "@tanstack/react-query";
import { getEvolutionAnalysis } from "@/shared/api/project-api";
import { projectQueryKeys } from "@/shared/api/project-query-keys";

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

interface WeakSpot {
  category: string;
  model: string;
  success_rate: number;
  failure_count: number;
  common_errors: string[];
}

interface StrongSpot {
  category: string;
  model: string;
  success_rate: number;
  task_count: number;
}

interface EvolutionRecommendation {
  recommendation_type: "model_switch" | "prompt_improvement" | "escalation_needed";
  category: string;
  description: string;
  confidence: number;
}

interface PerformanceAnalysis {
  project_id: string;
  analyzed_at: string;
  total_episodes: number;
  weak_spots: WeakSpot[];
  strong_spots: StrongSpot[];
  recommendations: EvolutionRecommendation[];
}

// ---------------------------------------------------------------------------
// Props
// ---------------------------------------------------------------------------

interface SelfEvolutionDashboardProps {
  projectId: string;
}

// ---------------------------------------------------------------------------
// Styles
// ---------------------------------------------------------------------------

const containerStyle: React.CSSProperties = {
  padding: "1.5rem",
  fontFamily: "system-ui, -apple-system, sans-serif",
};

const sectionStyle: React.CSSProperties = {
  marginBottom: "1.5rem",
};

const sectionTitleStyle: React.CSSProperties = {
  fontSize: "1.1rem",
  fontWeight: 600,
  marginBottom: "0.75rem",
  borderBottom: "1px solid #e0e0e0",
  paddingBottom: "0.5rem",
};

const cardStyle: React.CSSProperties = {
  border: "1px solid #e0e0e0",
  borderRadius: "8px",
  padding: "1rem",
  marginBottom: "0.5rem",
  backgroundColor: "#fafafa",
};

const badgeBase: React.CSSProperties = {
  display: "inline-block",
  padding: "0.15rem 0.5rem",
  borderRadius: "4px",
  fontSize: "0.75rem",
  fontWeight: 600,
  marginRight: "0.5rem",
};

const tableStyle: React.CSSProperties = {
  width: "100%",
  borderCollapse: "collapse",
  fontSize: "0.875rem",
};

const thStyle: React.CSSProperties = {
  textAlign: "left",
  padding: "0.5rem",
  borderBottom: "2px solid #e0e0e0",
  fontSize: "0.75rem",
  color: "#666",
  textTransform: "uppercase",
};

const tdStyle: React.CSSProperties = {
  padding: "0.5rem",
  borderBottom: "1px solid #eee",
};

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

function rateColor(rate: number): string {
  if (rate >= 0.9) return "#4caf50";
  if (rate >= 0.7) return "#ff9800";
  return "#f44336";
}

function rateBar(rate: number, width: number = 120): React.ReactNode {
  const pct = Math.round(rate * 100);
  return (
    <div style={{ display: "flex", alignItems: "center", gap: "0.5rem" }}>
      <div
        style={{
          width: `${width}px`,
          height: "8px",
          backgroundColor: "#e0e0e0",
          borderRadius: "4px",
          overflow: "hidden",
        }}
      >
        <div
          style={{
            width: `${pct}%`,
            height: "100%",
            backgroundColor: rateColor(rate),
            borderRadius: "4px",
          }}
        />
      </div>
      <span style={{ fontSize: "0.8rem", fontWeight: 500, color: rateColor(rate) }}>
        {pct}%
      </span>
    </div>
  );
}

function recTypeBadge(type: EvolutionRecommendation["recommendation_type"]): React.ReactNode {
  const styles: Record<string, React.CSSProperties> = {
    model_switch: { ...badgeBase, backgroundColor: "#e3f2fd", color: "#1565c0" },
    prompt_improvement: { ...badgeBase, backgroundColor: "#fff3e0", color: "#e65100" },
    escalation_needed: { ...badgeBase, backgroundColor: "#fce4ec", color: "#c62828" },
  };
  const labels: Record<string, string> = {
    model_switch: "Model Switch",
    prompt_improvement: "Prompt Tuning",
    escalation_needed: "Escalation",
  };
  return <span style={styles[type]}>{labels[type]}</span>;
}

// ---------------------------------------------------------------------------
// Component
// ---------------------------------------------------------------------------

export function SelfEvolutionDashboard({ projectId }: SelfEvolutionDashboardProps) {
  const { data, isLoading, error } = useQuery<PerformanceAnalysis>({
    queryKey: projectQueryKeys.evolution.analysis(projectId),
    queryFn: () => getEvolutionAnalysis(projectId),
    refetchInterval: 60_000,
  });

  if (isLoading) {
    return (
      <div style={containerStyle}>
        <p style={{ color: "#999" }}>Loading evolution analysis...</p>
      </div>
    );
  }

  if (error) {
    return (
      <div style={containerStyle}>
        <p style={{ color: "#f44336" }}>
          Failed to load evolution analysis: {String(error)}
        </p>
      </div>
    );
  }

  if (!data) {
    return (
      <div style={containerStyle}>
        <p style={{ color: "#999" }}>No analysis data available.</p>
      </div>
    );
  }

  const analyzedDate = new Date(data.analyzed_at).toLocaleString();

  return (
    <div style={containerStyle}>
      <h2 style={{ fontSize: "1.3rem", fontWeight: 700, marginBottom: "0.25rem" }}>
        Self-Evolution Dashboard
      </h2>
      <p style={{ color: "#888", fontSize: "0.85rem", marginBottom: "1.5rem" }}>
        Analyzed at {analyzedDate} | {data.total_episodes} episodes total
      </p>

      {/* Recommendations */}
      {data.recommendations.length > 0 && (
        <div style={sectionStyle}>
          <h3 style={sectionTitleStyle}>Evolution Recommendations</h3>
          {data.recommendations.map((rec, i) => (
            <div key={i} style={cardStyle}>
              <div style={{ marginBottom: "0.25rem" }}>
                {recTypeBadge(rec.recommendation_type)}
                <span style={{ ...badgeBase, backgroundColor: "#f5f5f5", color: "#333" }}>
                  {rec.category}
                </span>
              </div>
              <p style={{ margin: "0.5rem 0 0.25rem", fontSize: "0.9rem" }}>{rec.description}</p>
              <p style={{ margin: 0, fontSize: "0.75rem", color: "#999" }}>
                Confidence: {Math.round(rec.confidence * 100)}%
              </p>
            </div>
          ))}
        </div>
      )}

      {/* Weak Spots */}
      <div style={sectionStyle}>
        <h3 style={sectionTitleStyle}>
          Weak Spots
          {data.weak_spots.length === 0 && (
            <span style={{ fontWeight: 400, fontSize: "0.85rem", color: "#999", marginLeft: "0.5rem" }}>
              None detected
            </span>
          )}
        </h3>
        {data.weak_spots.length > 0 && (
          <table style={tableStyle}>
            <thead>
              <tr>
                <th style={thStyle}>Category</th>
                <th style={thStyle}>Model</th>
                <th style={thStyle}>Success Rate</th>
                <th style={thStyle}>Failures</th>
                <th style={thStyle}>Common Errors</th>
              </tr>
            </thead>
            <tbody>
              {data.weak_spots.map((spot, i) => (
                <tr key={i}>
                  <td style={tdStyle}>{spot.category}</td>
                  <td style={tdStyle}>
                    <code style={{ fontSize: "0.8rem" }}>{spot.model}</code>
                  </td>
                  <td style={tdStyle}>{rateBar(spot.success_rate)}</td>
                  <td style={tdStyle}>
                    <span style={{ color: "#f44336", fontWeight: 600 }}>{spot.failure_count}</span>
                  </td>
                  <td style={tdStyle}>
                    {spot.common_errors.length > 0 ? (
                      <ul style={{ margin: 0, paddingLeft: "1rem", fontSize: "0.8rem" }}>
                        {spot.common_errors.slice(0, 3).map((err, j) => (
                          <li key={j} style={{ color: "#666" }}>
                            {err.length > 80 ? err.slice(0, 80) + "..." : err}
                          </li>
                        ))}
                      </ul>
                    ) : (
                      <span style={{ color: "#999" }}>-</span>
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>

      {/* Strong Spots */}
      <div style={sectionStyle}>
        <h3 style={sectionTitleStyle}>
          Strong Spots
          {data.strong_spots.length === 0 && (
            <span style={{ fontWeight: 400, fontSize: "0.85rem", color: "#999", marginLeft: "0.5rem" }}>
              Not enough data
            </span>
          )}
        </h3>
        {data.strong_spots.length > 0 && (
          <table style={tableStyle}>
            <thead>
              <tr>
                <th style={thStyle}>Category</th>
                <th style={thStyle}>Model</th>
                <th style={thStyle}>Success Rate</th>
                <th style={thStyle}>Tasks</th>
              </tr>
            </thead>
            <tbody>
              {data.strong_spots.map((spot, i) => (
                <tr key={i}>
                  <td style={tdStyle}>{spot.category}</td>
                  <td style={tdStyle}>
                    <code style={{ fontSize: "0.8rem" }}>{spot.model}</code>
                  </td>
                  <td style={tdStyle}>{rateBar(spot.success_rate)}</td>
                  <td style={tdStyle}>{spot.task_count}</td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </div>

      {/* Performance Trend placeholder */}
      <div style={sectionStyle}>
        <h3 style={sectionTitleStyle}>Performance Trend</h3>
        <div
          style={{
            border: "1px dashed #ccc",
            borderRadius: "8px",
            padding: "2rem",
            textAlign: "center",
            color: "#999",
            backgroundColor: "#fafafa",
          }}
        >
          <p style={{ margin: 0, fontSize: "0.9rem" }}>
            Weekly success rate trend will appear here once enough episodes are collected.
          </p>
          <p style={{ margin: "0.5rem 0 0", fontSize: "0.8rem" }}>
            Total episodes: {data.total_episodes} | Weak spots: {data.weak_spots.length} | Strong
            spots: {data.strong_spots.length}
          </p>
        </div>
      </div>
    </div>
  );
}
