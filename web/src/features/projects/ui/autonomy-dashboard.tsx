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

export function AutonomyDashboard({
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
