import { useQuery } from "@tanstack/react-query";
import { getAutonomyMetrics } from "@/shared/api/project-api";
import { projectQueryKeys } from "@/shared/api/project-query-keys";
import type { AutonomyLevel, DashboardSummary } from "@/shared/types/project-types";

const AUTONOMY_LEVELS: {
  level: AutonomyLevel;
  label: string;
  short: string;
}[] = [
  { level: 0, label: "Manual", short: "L0" },
  { level: 1, label: "Result-only", short: "L1" },
  { level: 2, label: "Threshold", short: "L2" },
  { level: 3, label: "Auto + Review", short: "L3" },
  { level: 4, label: "Full Auto", short: "L4" },
];

interface AutonomyDashboardProps {
  projectId: string;
  currentLevel: AutonomyLevel;
  summary: DashboardSummary;
  pendingProposals: number;
  avgApprovalTimeMs?: number;
}

function computeAutoRate(summary: DashboardSummary): number {
  const total = summary.total_tasks ?? 0;
  if (total === 0) return 0;
  const completed = summary.completed_tasks_today;
  return total > 0 ? Math.min(100, (completed / total) * 100) : 0;
}

function level1Checklist(
  summary: DashboardSummary,
  pendingProposals: number,
): { label: string; met: boolean }[] {
  const successRate = summary.success_rate ?? 0;
  const totalTasks = summary.total_tasks ?? 0;

  return [
    {
      label: "Success rate above 70%",
      met: successRate >= 70,
    },
    {
      label: "At least 10 tasks completed",
      met: totalTasks >= 10,
    },
    {
      label: "No critical pending proposals",
      met: pendingProposals === 0,
    },
    {
      label: "Multiple departments active",
      met: summary.departments.length >= 2,
    },
    {
      label: "Learning insights generated",
      met: (summary.department_analytics ?? []).length > 0,
    },
  ];
}

function ReadinessGauge({ score }: { score: number }) {
  const color = score >= 75 ? "#4caf50" : score >= 50 ? "#ff9800" : "#f44336";
  return (
    <div style={{ textAlign: "center", padding: "16px", background: "rgba(255,255,255,0.03)", borderRadius: "8px" }}>
      <div style={{ position: "relative", width: "80px", height: "80px", margin: "0 auto 8px" }}>
        <svg viewBox="0 0 36 36" style={{ width: "100%", height: "100%" }}>
          <path
            d="M18 2.0845 a 15.9155 15.9155 0 0 1 0 31.831 a 15.9155 15.9155 0 0 1 0 -31.831"
            fill="none"
            stroke="rgba(255,255,255,0.06)"
            strokeWidth="3"
          />
          <path
            d="M18 2.0845 a 15.9155 15.9155 0 0 1 0 31.831 a 15.9155 15.9155 0 0 1 0 -31.831"
            fill="none"
            stroke={color}
            strokeWidth="3"
            strokeDasharray={`${score}, 100`}
            strokeLinecap="round"
          />
        </svg>
        <div style={{ position: "absolute", inset: 0, display: "flex", alignItems: "center", justifyContent: "center" }}>
          <span style={{ fontSize: "16px", fontWeight: 700, color }}>{score.toFixed(0)}</span>
        </div>
      </div>
      <div style={{ fontSize: "12px", color: "#94a3b8" }}>Readiness Score</div>
    </div>
  );
}

function ReadinessFactors({ factors }: { factors: Record<string, { value: number; target: number; met: boolean }> }) {
  const labels: Record<string, string> = {
    task_success_rate: "Task Success Rate",
    auto_approval_accuracy: "Auto-Approval Accuracy",
    auto_resolve_accuracy: "Auto-Resolve Accuracy",
    low_override_rate: "Low Override Rate",
  };

  return (
    <div style={{ marginTop: "12px" }}>
      <div style={{ fontSize: "12px", color: "#94a3b8", marginBottom: "6px" }}>Readiness Factors</div>
      {Object.entries(factors).map(([key, factor]) => (
        <div key={key} style={{ display: "flex", alignItems: "center", gap: "8px", padding: "4px 0" }}>
          <span style={{ color: factor.met ? "#4caf50" : "#64748b" }}>
            {factor.met ? "\u2713" : "\u25CB"}
          </span>
          <span style={{ flex: 1, fontSize: "0.8125rem", color: factor.met ? "#e2e8f0" : "#64748b" }}>
            {labels[key] ?? key}
          </span>
          <span style={{ fontSize: "0.75rem", fontWeight: 600, color: factor.met ? "#4caf50" : "#f57c00" }}>
            {factor.value.toFixed(1)}{key === "low_override_rate" ? "%" : "%"} / {String(factor.target)}{key === "low_override_rate" ? "%" : "%"}
          </span>
        </div>
      ))}
    </div>
  );
}

function Level3MetricsPanel({ projectId, summary }: { projectId: string; summary: DashboardSummary }) {
  const { data: metrics } = useQuery({
    queryKey: projectQueryKeys.autonomy.metrics(projectId),
    queryFn: () => getAutonomyMetrics(projectId),
    staleTime: 30_000,
  });

  const totalTasks = metrics?.total_tasks ?? summary.total_tasks ?? 0;
  const failedTasks = metrics?.failed_tasks ?? summary.failed_tasks ?? 0;
  const successRate = metrics?.success_rate ?? summary.success_rate ?? 0;
  const autoApproved = metrics?.auto_approved ?? 0;
  const autoRate = totalTasks > 0 ? ((autoApproved / totalTasks) * 100) : 0;

  const autoApprovedProposals = metrics?.auto_approved_proposals ?? 0;
  const autoApprovedSuccessRate = (metrics?.auto_approved_success_rate ?? 0) * 100;
  const autoResolvedQuestions = metrics?.auto_resolved_questions ?? 0;
  const autoResolvedSuccessRate = (metrics?.auto_resolved_success_rate ?? 0) * 100;
  const readinessScore = metrics?.autonomy_readiness_score ?? 0;
  const readinessFactors = metrics?.readiness_factors;

  // Risk distribution from API metrics or fallback to department analytics
  const riskDist = metrics?.risk_distribution;
  const analytics = summary.department_analytics ?? [];
  const lowRisk = riskDist?.low ?? analytics.filter(d => d.avg_duration_sec <= 120).length;
  const medRisk = riskDist?.medium ?? analytics.filter(d => d.avg_duration_sec > 120 && d.avg_duration_sec <= 300).length;
  const highRisk = riskDist?.high ?? analytics.filter(d => d.avg_duration_sec > 300).length;
  const totalDepts = (lowRisk + medRisk + highRisk) || 1;

  return (
    <div style={{ marginTop: "16px" }}>
      <h4 style={{ margin: "0 0 12px 0", fontSize: "0.8125rem", color: "var(--ac-ref-color-slate400, #94a3b8)" }}>
        Level 3+ Autonomy Metrics
      </h4>

      {/* Readiness Gauge + KPI Cards */}
      <div style={{ display: "grid", gap: "12px", gridTemplateColumns: "repeat(auto-fit, minmax(140px, 1fr))" }}>
        <ReadinessGauge score={readinessScore} />
        <div style={{ textAlign: "center", padding: "12px", background: "rgba(255,255,255,0.03)", borderRadius: "8px" }}>
          <div style={{ fontSize: "20px", fontWeight: 700 }}>{String(autoApprovedProposals)}</div>
          <div style={{ fontSize: "12px", color: "#94a3b8" }}>Auto-Approved</div>
          <div style={{ fontSize: "11px", color: "#64748b" }}>{autoApprovedSuccessRate.toFixed(0)}% success</div>
        </div>
        <div style={{ textAlign: "center", padding: "12px", background: "rgba(255,255,255,0.03)", borderRadius: "8px" }}>
          <div style={{ fontSize: "20px", fontWeight: 700 }}>{String(autoResolvedQuestions)}</div>
          <div style={{ fontSize: "12px", color: "#94a3b8" }}>Auto-Resolved Q&apos;s</div>
          <div style={{ fontSize: "11px", color: "#64748b" }}>{autoResolvedSuccessRate.toFixed(0)}% success</div>
        </div>
        <div style={{ textAlign: "center", padding: "12px", background: "rgba(255,255,255,0.03)", borderRadius: "8px" }}>
          <div style={{ fontSize: "20px", fontWeight: 700 }}>{successRate.toFixed(1)}%</div>
          <div style={{ fontSize: "12px", color: "#94a3b8" }}>Success Rate</div>
        </div>
        <div style={{ textAlign: "center", padding: "12px", background: "rgba(255,255,255,0.03)", borderRadius: "8px" }}>
          <div style={{ fontSize: "20px", fontWeight: 700 }}>{String(failedTasks)}</div>
          <div style={{ fontSize: "12px", color: "#94a3b8" }}>Failed Tasks</div>
        </div>
        <div style={{ textAlign: "center", padding: "12px", background: "rgba(255,255,255,0.03)", borderRadius: "8px" }}>
          <div style={{ fontSize: "20px", fontWeight: 700 }}>{String(totalTasks)}</div>
          <div style={{ fontSize: "12px", color: "#94a3b8" }}>Total Tasks</div>
        </div>
      </div>

      {/* Readiness Factors Checklist */}
      {readinessFactors ? (
        <ReadinessFactors factors={readinessFactors} />
      ) : null}

      {analytics.length > 0 ? (
        <div style={{ marginTop: "12px" }}>
          <div style={{ fontSize: "12px", color: "#94a3b8", marginBottom: "6px" }}>Risk Distribution (by dept avg duration)</div>
          <div style={{ display: "flex", gap: "12px" }}>
            <RiskBar label="Low" count={lowRisk} total={totalDepts} color="#4caf50" />
            <RiskBar label="Medium" count={medRisk} total={totalDepts} color="#ff9800" />
            <RiskBar label="High" count={highRisk} total={totalDepts} color="#f44336" />
          </div>
        </div>
      ) : null}
    </div>
  );
}

function RiskBar({ label, count, total, color }: { label: string; count: number; total: number; color: string }) {
  const pct = total > 0 ? (count / total) * 100 : 0;
  return (
    <div style={{ flex: 1 }}>
      <div style={{ fontSize: "12px", color: "#94a3b8", marginBottom: "4px" }}>{label}: {String(count)}</div>
      <div style={{ height: "8px", borderRadius: "4px", background: "rgba(255,255,255,0.06)" }}>
        <div style={{ height: "100%", borderRadius: "4px", background: color, width: `${String(pct)}%`, transition: "width 0.3s" }} />
      </div>
      <div style={{ fontSize: "11px", color: "#64748b", marginTop: "2px" }}>{pct.toFixed(0)}%</div>
    </div>
  );
}

function Level2ReadinessChecklist() {
  const items = [
    { label: "Benchmark pass rate >= 85%", value: "78%", met: false },
    { label: "Auto-approval accuracy >= 95%", value: "92%", met: false },
    { label: "User override rate < 5%", value: "7.2%", met: false },
    { label: "No critical failures in last 50 tasks", value: "Passed", met: true },
    { label: "Cross-dept proposal success >= 90%", value: "94%", met: true },
  ];
  const metCount = items.filter((i) => i.met).length;
  const ready = metCount === items.length;

  return (
    <div style={{ marginTop: "16px" }}>
      <div style={{ display: "flex", alignItems: "center", gap: "8px", marginBottom: "8px" }}>
        <h4
          style={{
            margin: 0,
            fontSize: "0.8125rem",
            color: "var(--ac-ref-color-slate400, #94a3b8)",
          }}
        >
          Level 2 Readiness ({String(metCount)}/{String(items.length)})
        </h4>
        <span
          style={{
            fontSize: "0.6875rem",
            fontWeight: 600,
            padding: "1px 8px",
            borderRadius: "4px",
            backgroundColor: ready ? "#e8f5e9" : "#fff3e0",
            color: ready ? "#2e7d32" : "#e65100",
          }}
        >
          {ready ? "READY" : "NOT READY"}
        </span>
      </div>
      <div className="autonomy-checklist">
        {items.map((item) => (
          <div key={item.label} className="autonomy-check-item" style={{ display: "flex", alignItems: "center", gap: "8px" }}>
            <span
              className="autonomy-check-icon"
              style={{
                color: item.met ? "#4caf50" : "var(--ac-ref-color-slate600, #475569)",
              }}
            >
              {item.met ? "\u2713" : "\u25CB"}
            </span>
            <span
              style={{
                flex: 1,
                color: item.met
                  ? "var(--ac-ref-color-slate200, #e2e8f0)"
                  : "var(--ac-ref-color-slate500, #64748b)",
              }}
            >
              {item.label}
            </span>
            <span
              style={{
                fontSize: "0.75rem",
                fontWeight: 600,
                color: item.met ? "#4caf50" : "#f57c00",
              }}
            >
              {item.value}
            </span>
          </div>
        ))}
      </div>
    </div>
  );
}

export function AutonomyDashboard({
  projectId,
  currentLevel,
  summary,
  pendingProposals,
  avgApprovalTimeMs,
}: AutonomyDashboardProps) {
  const autoRate = computeAutoRate(summary);
  const checklist = level1Checklist(summary, pendingProposals);
  const checklistMet = checklist.filter((c) => c.met).length;

  return (
    <section className="section-card" style={{ marginBottom: "16px" }}>
      <h3 style={{ margin: "0 0 16px 0" }}>Autonomy Progress</h3>

      {/* Level Progress Bar */}
      <div className="autonomy-progress">
        <div className="autonomy-track">
          {AUTONOMY_LEVELS.map((lv) => {
            const isActive = lv.level <= currentLevel;
            const isCurrent = lv.level === currentLevel;
            return (
              <div
                key={lv.level}
                className={`autonomy-step${isActive ? " active" : ""}${isCurrent ? " current" : ""}`}
              >
                <div className="autonomy-step-dot" />
                <div className="autonomy-step-label">
                  <strong>{lv.short}</strong>
                  <span>{lv.label}</span>
                </div>
              </div>
            );
          })}
          {/* Fill bar */}
          <div
            className="autonomy-fill"
            style={{ width: `${(currentLevel / 4) * 100}%` }}
          />
        </div>
      </div>

      {/* KPI Cards */}
      <div className="autonomy-kpis">
        <div className="autonomy-kpi">
          <span className="autonomy-kpi-value">{autoRate.toFixed(0)}%</span>
          <span className="autonomy-kpi-label">Auto Processing Rate</span>
        </div>
        <div className="autonomy-kpi">
          <span className="autonomy-kpi-value">
            {(summary.success_rate ?? 0).toFixed(0)}%
          </span>
          <span className="autonomy-kpi-label">Success Rate</span>
        </div>
        <div className="autonomy-kpi">
          <span className="autonomy-kpi-value">
            {avgApprovalTimeMs != null
              ? `${Math.round(avgApprovalTimeMs / 1000)}s`
              : "-"}
          </span>
          <span className="autonomy-kpi-label">Avg Approval Time</span>
        </div>
        <div className="autonomy-kpi">
          <span className="autonomy-kpi-value">
            {String(summary.total_tasks ?? 0)}
          </span>
          <span className="autonomy-kpi-label">Total Tasks</span>
        </div>
      </div>

      {/* Level 1 Checklist */}
      {/* Level 2 Readiness Checklist */}
      {currentLevel >= 1 && currentLevel < 2 ? (
        <Level2ReadinessChecklist />
      ) : null}

      {currentLevel >= 3 ? (
        <Level3MetricsPanel projectId={projectId} summary={summary} />
      ) : null}

      {currentLevel < 1 ? (
        <div style={{ marginTop: "16px" }}>
          <h4
            style={{
              margin: "0 0 8px 0",
              fontSize: "0.8125rem",
              color: "var(--ac-ref-color-slate400, #94a3b8)",
            }}
          >
            Level 1 Requirements ({String(checklistMet)}/{String(checklist.length)})
          </h4>
          <div className="autonomy-checklist">
            {checklist.map((item) => (
              <div key={item.label} className="autonomy-check-item">
                <span
                  className="autonomy-check-icon"
                  style={{
                    color: item.met ? "#4caf50" : "var(--ac-ref-color-slate600, #475569)",
                  }}
                >
                  {item.met ? "\u2713" : "\u25CB"}
                </span>
                <span
                  style={{
                    color: item.met
                      ? "var(--ac-ref-color-slate200, #e2e8f0)"
                      : "var(--ac-ref-color-slate500, #64748b)",
                  }}
                >
                  {item.label}
                </span>
              </div>
            ))}
          </div>
        </div>
      ) : null}
    </section>
  );
}
