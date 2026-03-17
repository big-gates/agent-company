import type { Episode, EpisodeOutcome, LearningInsight } from "@/shared/types/project-types";

interface DayBucket {
  date: string;
  total: number;
  successes: number;
  rate: number;
  insightCount: number;
}

function outcomeIsSuccess(outcome: EpisodeOutcome): boolean {
  return outcome.status === "success";
}

function dateKey(iso: string): string {
  try {
    return new Date(iso).toISOString().slice(0, 10);
  } catch {
    return iso.slice(0, 10);
  }
}

function buildBuckets(
  episodes: Episode[],
  insights: LearningInsight[],
): DayBucket[] {
  const map = new Map<string, { total: number; successes: number }>();

  for (const ep of episodes) {
    const key = dateKey(ep.created_at);
    const existing = map.get(key);
    const isSuccess = outcomeIsSuccess(ep.outcome);
    if (existing) {
      existing.total += 1;
      if (isSuccess) existing.successes += 1;
    } else {
      map.set(key, { total: 1, successes: isSuccess ? 1 : 0 });
    }
  }

  const insightMap = new Map<string, number>();
  for (const ins of insights) {
    const key = dateKey(ins.created_at);
    insightMap.set(key, (insightMap.get(key) ?? 0) + 1);
  }

  // Sort by date
  const dates = Array.from(map.keys()).sort();
  return dates.map((d) => {
    const data = map.get(d)!;
    return {
      date: d,
      total: data.total,
      successes: data.successes,
      rate: data.total > 0 ? (data.successes / data.total) * 100 : 0,
      insightCount: insightMap.get(d) ?? 0,
    };
  });
}

export function LearningTrendChart({
  episodes,
  insights,
}: {
  episodes: Episode[];
  insights: LearningInsight[];
}) {
  const buckets = buildBuckets(episodes, insights);

  if (buckets.length < 2) {
    return (
      <div
        style={{
          padding: "16px",
          textAlign: "center",
          fontSize: "0.8125rem",
          color: "var(--ac-ref-color-slate400, #94a3b8)",
        }}
      >
        Need at least 2 days of data to show trend chart.
      </div>
    );
  }

  // SVG dimensions
  const width = 600;
  const height = 160;
  const paddingX = 40;
  const paddingY = 20;
  const chartW = width - paddingX * 2;
  const chartH = height - paddingY * 2;

  const maxTotal = Math.max(...buckets.map((b) => b.total), 1);
  const lastN = buckets.slice(-14); // Show last 14 days max

  const xStep = lastN.length > 1 ? chartW / (lastN.length - 1) : 0;

  // Build success rate path
  const ratePoints = lastN.map((b, i) => {
    const x = paddingX + i * xStep;
    const y = paddingY + chartH - (b.rate / 100) * chartH;
    return { x, y };
  });

  const ratePath =
    ratePoints.length > 0
      ? `M ${ratePoints.map((p) => `${p.x.toFixed(1)},${p.y.toFixed(1)}`).join(" L ")}`
      : "";

  // Build volume bars
  const barWidth = Math.max(4, xStep * 0.4);

  return (
    <div className="section-card" style={{ marginBottom: "16px" }}>
      <h3 style={{ margin: "0 0 12px 0" }}>Learning Trend</h3>

      <svg
        viewBox={`0 0 ${width} ${height}`}
        style={{
          width: "100%",
          height: "auto",
          maxHeight: "200px",
        }}
      >
        {/* Grid lines */}
        {[0, 25, 50, 75, 100].map((pct) => {
          const y = paddingY + chartH - (pct / 100) * chartH;
          return (
            <g key={pct}>
              <line
                x1={paddingX}
                y1={y}
                x2={paddingX + chartW}
                y2={y}
                stroke="rgba(148,163,184,0.1)"
                strokeDasharray="4 4"
              />
              <text
                x={paddingX - 4}
                y={y + 3}
                textAnchor="end"
                fill="#64748b"
                fontSize="9"
              >
                {pct}%
              </text>
            </g>
          );
        })}

        {/* Volume bars */}
        {lastN.map((b, i) => {
          const x = paddingX + i * xStep;
          const barH = (b.total / maxTotal) * (chartH * 0.3);
          return (
            <rect
              key={`bar-${b.date}`}
              x={x - barWidth / 2}
              y={paddingY + chartH - barH}
              width={barWidth}
              height={barH}
              fill="rgba(129,140,248,0.2)"
              rx={2}
            />
          );
        })}

        {/* Success rate line */}
        {ratePath ? (
          <path
            d={ratePath}
            fill="none"
            stroke="#4caf50"
            strokeWidth={2}
            strokeLinejoin="round"
          />
        ) : null}

        {/* Rate dots */}
        {ratePoints.map((p, i) => (
          <circle
            key={`dot-${lastN[i].date}`}
            cx={p.x}
            cy={p.y}
            r={3}
            fill="#4caf50"
          />
        ))}

        {/* Insight markers */}
        {lastN.map((b, i) => {
          if (b.insightCount === 0) return null;
          const x = paddingX + i * xStep;
          return (
            <g key={`ins-${b.date}`}>
              <polygon
                points={`${x},${paddingY - 2} ${x - 4},${paddingY - 10} ${x + 4},${paddingY - 10}`}
                fill="#ff9800"
              />
              <text
                x={x}
                y={paddingY - 12}
                textAnchor="middle"
                fill="#ff9800"
                fontSize="8"
              >
                {b.insightCount}
              </text>
            </g>
          );
        })}

        {/* X-axis labels (show first, middle, last) */}
        {lastN.map((b, i) => {
          if (
            i !== 0 &&
            i !== lastN.length - 1 &&
            i !== Math.floor(lastN.length / 2)
          )
            return null;
          const x = paddingX + i * xStep;
          return (
            <text
              key={`label-${b.date}`}
              x={x}
              y={height - 2}
              textAnchor="middle"
              fill="#64748b"
              fontSize="9"
            >
              {b.date.slice(5)}
            </text>
          );
        })}
      </svg>

      {/* Legend */}
      <div
        style={{
          display: "flex",
          gap: "16px",
          justifyContent: "center",
          marginTop: "8px",
          fontSize: "11px",
          color: "var(--ac-ref-color-slate400, #94a3b8)",
        }}
      >
        <span>
          <span
            style={{
              display: "inline-block",
              width: "10px",
              height: "10px",
              borderRadius: "50%",
              backgroundColor: "#4caf50",
              marginRight: "4px",
              verticalAlign: "middle",
            }}
          />
          Success Rate
        </span>
        <span>
          <span
            style={{
              display: "inline-block",
              width: "10px",
              height: "10px",
              borderRadius: "2px",
              backgroundColor: "rgba(129,140,248,0.4)",
              marginRight: "4px",
              verticalAlign: "middle",
            }}
          />
          Volume
        </span>
        <span>
          <span
            style={{
              display: "inline-block",
              width: "0",
              height: "0",
              borderLeft: "5px solid transparent",
              borderRight: "5px solid transparent",
              borderBottom: "8px solid #ff9800",
              marginRight: "4px",
              verticalAlign: "middle",
            }}
          />
          Insights
        </span>
      </div>
    </div>
  );
}
