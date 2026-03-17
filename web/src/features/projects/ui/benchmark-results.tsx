import { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { projectQueryKeys } from "@/shared/api/project-query-keys";
import { getBenchmarkResults } from "@/shared/api/project-api";

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

interface BenchmarkResult {
  task_name: string;
  category: string;
  difficulty: "easy" | "medium" | "hard";
  status: "pass" | "fail" | "skipped";
  duration_ms: number;
  model_a?: string;
  model_b?: string;
  score_a?: number;
  score_b?: number;
}

interface CategoryBreakdown {
  category: string;
  pass: number;
  fail: number;
  skipped: number;
  total: number;
}

interface BenchmarkResultsProps {
  projectId: string;
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

function buildCategoryBreakdown(results: BenchmarkResult[]): CategoryBreakdown[] {
  const map = new Map<string, CategoryBreakdown>();
  for (const r of results) {
    const existing = map.get(r.category);
    if (existing) {
      existing.total += 1;
      if (r.status === "pass") existing.pass += 1;
      else if (r.status === "fail") existing.fail += 1;
      else existing.skipped += 1;
    } else {
      map.set(r.category, {
        category: r.category,
        pass: r.status === "pass" ? 1 : 0,
        fail: r.status === "fail" ? 1 : 0,
        skipped: r.status === "skipped" ? 1 : 0,
        total: 1,
      });
    }
  }
  return Array.from(map.values()).sort((a, b) => b.total - a.total);
}

// ---------------------------------------------------------------------------
// Style constants
// ---------------------------------------------------------------------------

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

const STATUS_COLORS: Record<string, string> = {
  pass: "#4caf50",
  fail: "#f44336",
  skipped: "#9e9e9e",
};

const DIFFICULTY_COLORS: Record<string, string> = {
  easy: "#4caf50",
  medium: "#ff9800",
  hard: "#f44336",
};

// ---------------------------------------------------------------------------
// Results Table
// ---------------------------------------------------------------------------

function ResultsTable({ results }: { results: BenchmarkResult[] }) {
  if (results.length === 0) {
    return (
      <div style={{ padding: "24px", textAlign: "center", color: "#94a3b8", fontSize: "0.8125rem" }}>
        No benchmark results yet. Run a benchmark to see results here.
      </div>
    );
  }

  return (
    <div style={{ overflowX: "auto" }}>
      <table style={{ width: "100%", borderCollapse: "collapse" }}>
        <thead>
          <tr>
            <th style={headerStyle}>Task</th>
            <th style={headerStyle}>Category</th>
            <th style={headerStyle}>Difficulty</th>
            <th style={headerStyle}>Status</th>
            <th style={{ ...headerStyle, textAlign: "right" }}>Duration</th>
          </tr>
        </thead>
        <tbody>
          {results.map((r, i) => (
            <tr key={`${r.task_name}-${String(i)}`}>
              <td style={cellStyle}>{r.task_name}</td>
              <td style={cellStyle}>{r.category}</td>
              <td style={{ ...cellStyle, color: DIFFICULTY_COLORS[r.difficulty] ?? "#ccc" }}>
                {r.difficulty}
              </td>
              <td style={{ ...cellStyle, color: STATUS_COLORS[r.status] ?? "#ccc", fontWeight: 600 }}>
                {r.status.toUpperCase()}
              </td>
              <td style={{ ...cellStyle, textAlign: "right" }}>
                {r.duration_ms > 0 ? `${(r.duration_ms / 1000).toFixed(2)}s` : "-"}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

// ---------------------------------------------------------------------------
// Category Breakdown
// ---------------------------------------------------------------------------

function CategoryBreakdownSection({ categories }: { categories: CategoryBreakdown[] }) {
  if (categories.length === 0) {
    return null;
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: "8px" }}>
      {categories.map((c) => {
        const passRate = c.total > 0 ? (c.pass / c.total) * 100 : 0;
        return (
          <div key={c.category}>
            <div style={{ display: "flex", justifyContent: "space-between", fontSize: "0.8125rem", marginBottom: "3px" }}>
              <span>{c.category}</span>
              <span>
                <span style={{ color: "#4caf50" }}>{c.pass}</span>
                {" / "}
                <span style={{ color: "#f44336" }}>{c.fail}</span>
                {c.skipped > 0 ? <span style={{ color: "#9e9e9e" }}> ({c.skipped} skipped)</span> : null}
              </span>
            </div>
            <div style={{ height: "8px", borderRadius: "4px", background: "rgba(255,255,255,0.06)", overflow: "hidden", display: "flex" }}>
              <div style={{ height: "100%", width: `${passRate}%`, background: "#4caf50", transition: "width 0.3s ease" }} />
              <div style={{ height: "100%", width: `${c.total > 0 ? (c.fail / c.total) * 100 : 0}%`, background: "#f44336", transition: "width 0.3s ease" }} />
            </div>
          </div>
        );
      })}
    </div>
  );
}

// ---------------------------------------------------------------------------
// A/B Comparison
// ---------------------------------------------------------------------------

function ABComparison({ results }: { results: BenchmarkResult[] }) {
  const abResults = results.filter((r) => r.model_a && r.model_b);
  if (abResults.length === 0) {
    return (
      <div style={{ padding: "16px", textAlign: "center", color: "#94a3b8", fontSize: "0.8125rem" }}>
        No A/B comparison data available. Run an A/B benchmark to see side-by-side model comparison.
      </div>
    );
  }

  return (
    <div style={{ overflowX: "auto" }}>
      <table style={{ width: "100%", borderCollapse: "collapse" }}>
        <thead>
          <tr>
            <th style={headerStyle}>Task</th>
            <th style={headerStyle}>Model A</th>
            <th style={{ ...headerStyle, textAlign: "right" }}>Score A</th>
            <th style={headerStyle}>Model B</th>
            <th style={{ ...headerStyle, textAlign: "right" }}>Score B</th>
            <th style={headerStyle}>Winner</th>
          </tr>
        </thead>
        <tbody>
          {abResults.map((r, i) => {
            const winner =
              (r.score_a ?? 0) > (r.score_b ?? 0)
                ? "A"
                : (r.score_b ?? 0) > (r.score_a ?? 0)
                  ? "B"
                  : "Tie";
            return (
              <tr key={`${r.task_name}-ab-${String(i)}`}>
                <td style={cellStyle}>{r.task_name}</td>
                <td style={cellStyle}>{r.model_a}</td>
                <td style={{ ...cellStyle, textAlign: "right" }}>{r.score_a?.toFixed(1) ?? "-"}</td>
                <td style={cellStyle}>{r.model_b}</td>
                <td style={{ ...cellStyle, textAlign: "right" }}>{r.score_b?.toFixed(1) ?? "-"}</td>
                <td style={{ ...cellStyle, fontWeight: 600, color: winner === "Tie" ? "#9e9e9e" : "var(--md-sys-color-primary, #6750a4)" }}>
                  {winner}
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}

// ---------------------------------------------------------------------------
// Main Component
// ---------------------------------------------------------------------------

type TabId = "results" | "categories" | "ab";

export function BenchmarkResults({ projectId }: BenchmarkResultsProps) {
  const [activeTab, setActiveTab] = useState<TabId>("results");

  const benchmarkQuery = useQuery({
    queryKey: projectQueryKeys.benchmarks.results(projectId),
    queryFn: () => getBenchmarkResults(projectId),
    refetchInterval: 60_000,
  });

  const runs = benchmarkQuery.data?.runs ?? [];
  // Flatten results from the latest run
  const latestRun = runs[0];
  const rawResults = (latestRun?.summary?.results ?? latestRun?.results ?? []) as unknown;
  const results: BenchmarkResult[] = Array.isArray(rawResults) ? rawResults as BenchmarkResult[] : [];
  const categories = buildCategoryBreakdown(results);

  const tabs: { id: TabId; label: string }[] = [
    { id: "results", label: `Results${results.length > 0 ? ` (${results.length})` : ""}` },
    { id: "categories", label: "Categories" },
    { id: "ab", label: "A/B Comparison" },
  ];

  return (
    <section className="section-card" style={{ padding: "16px" }}>
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: "12px" }}>
        <h4 style={{ margin: 0, fontSize: "0.875rem" }}>Benchmark Results</h4>
        {latestRun ? (
          <span style={{ fontSize: "0.75rem", color: "var(--md-sys-color-on-surface-variant, #cac4d0)" }}>
            Run: {latestRun.run_id}
          </span>
        ) : null}
      </div>

      {benchmarkQuery.isLoading ? (
        <div style={{ padding: "24px", textAlign: "center", color: "#94a3b8", fontSize: "0.8125rem" }}>
          Loading benchmark data...
        </div>
      ) : (
        <>
          {/* Tabs */}
          <div style={{ display: "flex", gap: "4px", marginBottom: "12px", borderBottom: "1px solid rgba(255,255,255,0.08)", paddingBottom: "8px" }}>
            {tabs.map((t) => (
              <button
                key={t.id}
                onClick={() => setActiveTab(t.id)}
                style={{
                  padding: "6px 14px",
                  fontSize: "0.8125rem",
                  border: "none",
                  borderRadius: "6px",
                  cursor: "pointer",
                  background: activeTab === t.id ? "var(--md-sys-color-primary, #6750a4)" : "transparent",
                  color: activeTab === t.id ? "var(--md-sys-color-on-primary, #fff)" : "var(--md-sys-color-on-surface-variant, #cac4d0)",
                  transition: "background 0.2s",
                }}
              >
                {t.label}
              </button>
            ))}
          </div>

          {/* Tab content */}
          {activeTab === "results" ? <ResultsTable results={results} /> : null}
          {activeTab === "categories" ? <CategoryBreakdownSection categories={categories} /> : null}
          {activeTab === "ab" ? <ABComparison results={results} /> : null}
        </>
      )}
    </section>
  );
}
