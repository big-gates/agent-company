import { useQuery, useMutation, useQueryClient } from "@tanstack/react-query";
import { useParams, Link } from "react-router-dom";
import { useState, useCallback, useEffect } from "react";

import {
  getDashboardSummary,
  listProposals,
  approveProposal,
  rejectProposal,
  createDepartment,
  deleteDepartment,
  updateAgent,
  updateProject,
  getLearningInsights,
  listSharedContexts,
  getProjectGraph,
  pauseDepartmentLoop,
  resumeDepartmentLoop,
  getLoopStatuses,
  respondToTask,
} from "@/shared/api/project-api";
import { projectQueryKeys } from "@/shared/api/project-query-keys";
import type {
  AgentOverview,
  AgentType,
  AutonomyLevel,
  CreateDepartmentRequest,
  DepartmentAnalytics,
  DepartmentCategory,
  DepartmentOverview,
  GraphNode,
  LearningInsight,
  NodeAssessment,
  Proposal,
  SharedContext,
  TrendDirection,
  WsEvent,
} from "@/shared/types/project-types";
import { PageShell } from "@/shared/ui/components/page-shell";
import { PathAutocomplete } from "@/shared/ui/components/path-autocomplete";
import { usePageTitle } from "@/shared/ui/hooks/use-page-title";
import { useProjectWebSocket } from "@/shared/ui/hooks/use-project-websocket";
import { useExecutionStore } from "../store/execution-store";
import { ActivityFeed } from "../ui/activity-feed";
import { AlertPanel } from "../ui/alert-panel";
import { AutonomyDashboard } from "../ui/autonomy-dashboard";
import { ChatOverlay } from "../ui/chat-overlay";
import { CollaborationFlow } from "../ui/collaboration-flow";
import { ExecutionTimeline } from "../ui/execution-timeline";
import { NotificationCenter } from "../ui/notification-center";
import { CostDashboard } from "../ui/cost-dashboard";
import { PerformanceMetrics } from "../ui/performance-metrics";
import { BenchmarkResults } from "../ui/benchmark-results";
import { HealthReportPanel } from "../ui/health-report-panel";
import { WorkflowTemplatePanel } from "../ui/workflow-template-panel";
import { ModelRoutingDashboard } from "../ui/model-routing-dashboard";
import { ShadowDashboard } from "../ui/shadow-dashboard";
import { ExperimentPanel } from "../ui/experiment-panel";
import { BudgetPanel } from "../ui/budget-panel";
import { OperationsSummary } from "../ui/operations-summary";
import { AgentWorkloadPanel } from "../ui/agent-workload-panel";
import { DevelopmentOpportunitiesPanel } from "../ui/development-opportunities-panel";
import { SuggestionInbox } from "../ui/suggestion-inbox";

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

const PRESET_CATEGORIES: readonly {
  value: DepartmentCategory;
  label: string;
}[] = [
  { value: "backend", label: "Backend" },
  { value: "frontend", label: "Frontend" },
  { value: "mobile", label: "Mobile (Android/iOS)" },
  { value: "ml", label: "ML / AI" },
  { value: "devops", label: "DevOps / Infra" },
  { value: "qa", label: "QA / Testing" },
  { value: "design", label: "Design" },
  { value: "finance", label: "Finance" },
  { value: "business", label: "Business" },
  { value: "marketing", label: "Marketing" },
  { value: "legal", label: "Legal" },
  { value: "hr", label: "HR" },
] as const;

const DOMAIN_TYPE_OPTIONS = [
  { value: "development", label: "Development (default)" },
  { value: "finance", label: "Finance" },
  { value: "legal", label: "Legal" },
  { value: "business", label: "Business" },
  { value: "marketing", label: "Marketing" },
  { value: "custom", label: "Custom" },
] as const;

const AGENT_TYPE_OPTIONS: readonly AgentType[] = [
  "claude",
  "codex",
  "gemini",
] as const;

const AUTONOMY_LABELS: Record<AutonomyLevel, { label: string; description: string }> = {
  0: { label: "L0: Manual", description: "Every step requires human approval" },
  1: { label: "L1: Result-only", description: "Agents execute autonomously, humans approve final results" },
  2: { label: "L2: Threshold", description: "Auto-approve below cost/risk threshold, flag high-impact" },
  3: { label: "L3: Auto + Review", description: "Full auto-execution with post-hoc human review" },
  4: { label: "L4: Full Auto", description: "Fully autonomous — no human approval required" },
};

const INSIGHT_TYPE_LABELS: Record<LearningInsight["insight_type"], { label: string; color: string }> = {
  failure_pattern: { label: "Failure Pattern", color: "#f44336" },
  success_pattern: { label: "Success Pattern", color: "#4caf50" },
  file_hotspot: { label: "File Hotspot", color: "#ff9800" },
  duration_anomaly: { label: "Duration Anomaly", color: "#2196f3" },
  cross_department_correlation: { label: "Cross-Dept", color: "#9c27b0" },
};

const IMPACT_COLORS: Record<string, string> = {
  critical: "#f44336",
  high: "#ff9800",
  medium: "#2196f3",
  low: "#9e9e9e",
};

// ---------------------------------------------------------------------------
// CollapsibleSection
// ---------------------------------------------------------------------------

function CollapsibleSection({ title, children }: { title: string; children: React.ReactNode }) {
  const [open, setOpen] = useState(false);
  return (
    <section style={{ marginTop: "16px" }}>
      <button
        onClick={() => setOpen((prev) => !prev)}
        style={{
          display: "flex",
          alignItems: "center",
          gap: "8px",
          width: "100%",
          padding: "10px 14px",
          border: "none",
          borderRadius: "8px",
          background: "rgba(255,255,255,0.04)",
          color: "var(--md-sys-color-on-surface, #e6e0e9)",
          fontSize: "0.875rem",
          fontWeight: 600,
          cursor: "pointer",
          textAlign: "left",
        }}
      >
        <span style={{ transform: open ? "rotate(90deg)" : "rotate(0deg)", transition: "transform 0.2s", display: "inline-block" }}>
          {"\u25B6"}
        </span>
        {title}
      </button>
      {open ? <div style={{ marginTop: "12px" }}>{children}</div> : null}
    </section>
  );
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

function formatCategory(category: DepartmentCategory): string {
  if (typeof category === "string") {
    return category;
  }
  return category.custom;
}

const STATUS_COLORS: Record<AgentOverview["status"], string> = {
  idle: "#9e9e9e",
  working: "#4caf50",
  error: "#f44336",
};

const STALE_THRESHOLD_MS = 30_000;

function formatElapsed(ms: number): string {
  const totalSec = Math.floor(ms / 1000);
  const min = Math.floor(totalSec / 60);
  const sec = totalSec % 60;
  return min > 0 ? `${String(min)}m ${String(sec)}s` : `${String(sec)}s`;
}

function useNowTick(enabled: boolean, intervalMs = 1000): number {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    if (!enabled) return;
    const id = setInterval(() => setNow(Date.now()), intervalMs);
    return () => clearInterval(id);
  }, [enabled, intervalMs]);
  return now;
}

// ---------------------------------------------------------------------------
// Summary Cards (Step 5)
// ---------------------------------------------------------------------------

function successRateColor(rate: number): string {
  if (rate >= 80) return "#4caf50";
  if (rate >= 60) return "#ff9800";
  return "#f44336";
}

function formatDuration(sec: number): string {
  if (sec < 60) return `${String(sec)}s`;
  const m = Math.floor(sec / 60);
  const s = sec % 60;
  return s > 0 ? `${String(m)}m ${String(s)}s` : `${String(m)}m`;
}

function SummaryCards({
  projectId,
  activeTasks,
  completedToday,
  totalTasks,
  failedTasks,
  totalAgents,
  workingAgents,
  pendingProposals,
  successRate,
  contextCount,
  proposalCount,
}: {
  projectId: string;
  activeTasks: number;
  completedToday: number;
  totalTasks: number;
  failedTasks: number;
  totalAgents: number;
  workingAgents: number;
  pendingProposals: number;
  successRate: number;
  contextCount: number;
  proposalCount: number;
}) {
  const encodedId = encodeURIComponent(projectId);
  return (
    <div className="summary-cards-row">
      <Link to={`/projects/${encodedId}/kanban`} className="summary-card clickable" style={{ textDecoration: "none", color: "inherit" }}>
        <span className="summary-card-value">{String(activeTasks)}</span>
        <span className="summary-card-label">In Progress</span>
      </Link>
      <div className="summary-card">
        <span className="summary-card-value">{String(completedToday)}</span>
        <span className="summary-card-label">Completed Today</span>
      </div>
      <Link to={`/projects/${encodedId}/kanban`} className="summary-card clickable" style={{ textDecoration: "none", color: "inherit", borderColor: failedTasks > 0 ? "#f44336" : undefined }}>
        <span className="summary-card-value" style={{ color: failedTasks > 0 ? "#f44336" : undefined }}>
          {String(failedTasks)}
        </span>
        <span className="summary-card-label">Failed</span>
      </Link>
      <div className="summary-card">
        <span className="summary-card-value">{String(totalTasks)}</span>
        <span className="summary-card-label">Total Tasks</span>
      </div>
      <Link to={`/projects/${encodedId}/learning`} className="summary-card clickable" style={{ textDecoration: "none", color: "inherit" }}>
        <span
          className="summary-card-value"
          style={{ color: totalTasks > 0 ? successRateColor(successRate) : undefined }}
        >
          {totalTasks > 0 ? `${successRate.toFixed(0)}%` : "-"}
        </span>
        <span className="summary-card-label">Success Rate</span>
      </Link>
      <div className="summary-card">
        <span className="summary-card-value">
          {String(workingAgents)}/{String(totalAgents)}
        </span>
        <span className="summary-card-label">Agents Active</span>
      </div>
      <Link to={`/projects/${encodedId}/proposals`} className="summary-card clickable" style={{ textDecoration: "none", color: "inherit", borderColor: pendingProposals > 0 ? "#ff9800" : undefined }}>
        <span className="summary-card-value" style={{ color: pendingProposals > 0 ? "#ff9800" : undefined }}>
          {String(pendingProposals)}
        </span>
        <span className="summary-card-label">Pending Approvals</span>
      </Link>
      <div className="summary-card" style={{ borderColor: contextCount > 0 ? "#06b6d4" : undefined }}>
        <span className="summary-card-value" style={{ color: "#06b6d4" }}>
          {String(contextCount)}/{String(proposalCount)}
        </span>
        <span className="summary-card-label">Cross-Dept Activity</span>
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------------
// Autonomy Level Selector (Step 4)
// ---------------------------------------------------------------------------

function AutonomyLevelSelector({
  projectId,
  currentLevel,
}: {
  projectId: string;
  currentLevel: AutonomyLevel;
}) {
  const queryClient = useQueryClient();
  const mutation = useMutation({
    mutationFn: (level: AutonomyLevel) =>
      updateProject(projectId, {
        settings: { autonomy_level: level } as never,
      }),
    onSuccess: () => {
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.dashboard.summary(projectId),
      });
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.projects.detail(projectId),
      });
    },
  });

  return (
    <div className="autonomy-selector">
      <label htmlFor="autonomy-level" className="autonomy-label">
        Autonomy
      </label>
      <select
        id="autonomy-level"
        className="autonomy-select"
        value={currentLevel}
        onChange={(e) => mutation.mutate(Number(e.target.value) as AutonomyLevel)}
        disabled={mutation.isPending}
        title={AUTONOMY_LABELS[currentLevel].description}
      >
        {([0, 1, 2, 3, 4] as const).map((level) => (
          <option key={level} value={level}>
            {AUTONOMY_LABELS[level].label}
          </option>
        ))}
      </select>
    </div>
  );
}

// ---------------------------------------------------------------------------
// Impact Alerts Banner
// ---------------------------------------------------------------------------

function WaitingTasksSection({ projectId }: { projectId: string }) {
  const waitingTasks = useExecutionStore((s) => s.waitingTasks);
  const queryClient = useQueryClient();
  const [responses, setResponses] = useState<Record<string, string>>({});
  const [sending, setSending] = useState<Record<string, boolean>>({});

  const entries = Object.entries(waitingTasks);
  if (entries.length === 0) return null;

  async function handleSend(taskId: string, deptId: string) {
    const text = responses[taskId]?.trim();
    if (!text) return;
    setSending((prev) => ({ ...prev, [taskId]: true }));
    try {
      await respondToTask(projectId, deptId, taskId, text);
      setResponses((prev) => {
        const next = { ...prev };
        delete next[taskId];
        return next;
      });
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.dashboard.summary(projectId),
      });
    } finally {
      setSending((prev) => ({ ...prev, [taskId]: false }));
    }
  }

  return (
    <section className="section-card" style={{ marginBottom: "16px", borderLeft: "3px solid #f59e0b" }}>
      <h3 style={{ margin: "0 0 12px 0", color: "#f59e0b" }}>
        Agent Questions ({String(entries.length)})
      </h3>
      <div style={{ display: "flex", flexDirection: "column", gap: "12px" }}>
        {entries.map(([taskId, info]) => (
          <div key={taskId} style={{ background: "var(--ac-ref-color-slate800, #1e293b)", borderRadius: "6px", padding: "10px 12px" }}>
            <div style={{ fontSize: "11px", color: "var(--ac-ref-color-slate400, #94a3b8)", marginBottom: "4px" }}>
              Task {taskId.slice(0, 8)}...
            </div>
            <div style={{ fontSize: "13px", marginBottom: "8px", color: "var(--ac-ref-color-slate200, #e2e8f0)" }}>
              {info.question}
            </div>
            <div style={{ display: "flex", gap: "6px" }}>
              <textarea
                placeholder="Type your response..."
                value={responses[taskId] ?? ""}
                onChange={(e) => setResponses((prev) => ({ ...prev, [taskId]: e.target.value }))}
                rows={2}
                style={{
                  flex: 1, resize: "vertical", padding: "6px 8px",
                  borderRadius: "4px", border: "1px solid #555",
                  fontSize: "13px", fontFamily: "inherit",
                  background: "var(--ac-ref-color-slate900, #0f172a)",
                  color: "inherit",
                }}
              />
              <button
                type="button"
                className="button small"
                style={{ backgroundColor: "#f59e0b", color: "#000", alignSelf: "flex-end" }}
                onClick={() => void handleSend(taskId, info.deptId)}
                disabled={sending[taskId] || !(responses[taskId]?.trim())}
              >
                {sending[taskId] ? "Sending..." : "Send"}
              </button>
            </div>
          </div>
        ))}
      </div>
    </section>
  );
}

function ImpactAlerts() {
  const impactAlerts = useExecutionStore((s) => s.impactAlerts);
  const dismissImpact = useExecutionStore((s) => s.dismissImpact);

  if (impactAlerts.length === 0) return null;

  return (
    <section style={{ display: "flex", flexDirection: "column", gap: "8px", marginBottom: "16px" }}>
      {impactAlerts.map((alert, index) => {
        if (alert.type !== "impact:detected") return null;
        return (
          <div
            key={index}
            className="section-card"
            style={{ borderLeft: "4px solid #ff9800", padding: "12px 16px" }}
          >
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "flex-start" }}>
              <div style={{ flex: 1 }}>
                <strong style={{ color: "#ff9800" }}>{"\u26A0"} Impact Detected</strong>
                <p style={{ margin: "4px 0 0 0", fontSize: "0.875rem" }}>{alert.description}</p>
                {alert.sourceDepartmentId ? (
                  <p style={{ margin: "4px 0 0 0", fontSize: "0.75rem", color: "var(--md-sys-color-on-surface-variant, #666)" }}>
                    Source: {alert.sourceDepartmentId.slice(0, 8)}...
                  </p>
                ) : null}
                {alert.affectedFiles.length > 0 ? (
                  <div style={{ margin: "6px 0 0 0", fontSize: "0.75rem", color: "var(--md-sys-color-on-surface-variant, #666)" }}>
                    Files: {alert.affectedFiles.slice(0, 5).join(", ")}
                    {alert.affectedFiles.length > 5 ? ` +${String(alert.affectedFiles.length - 5)} more` : ""}
                  </div>
                ) : null}
              </div>
              <button
                type="button"
                onClick={() => dismissImpact(index)}
                style={{ background: "none", border: "none", cursor: "pointer", fontSize: "16px", color: "#999", padding: "0 0 0 8px" }}
              >
                {"\u2715"}
              </button>
            </div>
          </div>
        );
      })}
    </section>
  );
}

// ---------------------------------------------------------------------------
// Approval Gate Section (Step 1)
// ---------------------------------------------------------------------------

const AUTONOMY_POLICY_LABELS: Record<AutonomyLevel, string> = {
  0: "Manual \u2014 \uBAA8\uB4E0 \uC81C\uC548 \uC218\uB3D9 \uC2B9\uC778 \uD544\uC694",
  1: "Low-impact \uC81C\uC548 \uC790\uB3D9 \uC2B9\uC778",
  2: "Low+Medium-impact \uC81C\uC548 \uC790\uB3D9 \uC2B9\uC778",
  3: "Low+Medium+High-impact \uC81C\uC548 \uC790\uB3D9 \uC2B9\uC778",
  4: "Full Auto \u2014 \uBAA8\uB4E0 \uC81C\uC548 \uC790\uB3D9 \uC2B9\uC778",
};

function ApprovalGateSection({
  projectId,
  proposals,
  autonomyLevel,
}: {
  projectId: string;
  proposals: Proposal[];
  autonomyLevel: AutonomyLevel;
}) {
  const queryClient = useQueryClient();
  const [comments, setComments] = useState<Record<string, string>>({});

  const approveMutation = useMutation({
    mutationFn: ({ proposalId, comment }: { proposalId: string; comment?: string }) =>
      approveProposal(projectId, proposalId, comment ? { comment } : undefined),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: projectQueryKeys.proposals.all(projectId) });
      void queryClient.invalidateQueries({ queryKey: projectQueryKeys.dashboard.summary(projectId) });
    },
  });

  const rejectMutation = useMutation({
    mutationFn: (proposalId: string) => rejectProposal(projectId, proposalId),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: projectQueryKeys.proposals.all(projectId) });
      void queryClient.invalidateQueries({ queryKey: projectQueryKeys.dashboard.summary(projectId) });
    },
  });

  if (proposals.length === 0) return null;

  return (
    <section className="approval-gate-section">
      <div
        style={{
          padding: "8px 12px",
          marginBottom: "12px",
          borderRadius: "8px",
          backgroundColor: "var(--md-sys-color-surface-variant, #f0f0f0)",
          fontSize: "0.8125rem",
          color: "var(--md-sys-color-on-surface-variant, #666)",
        }}
      >
        Approval Policy: {AUTONOMY_POLICY_LABELS[autonomyLevel]}
      </div>
      <h3 className="section-heading">
        Pending Approvals ({String(proposals.length)})
      </h3>
      <div className="approval-cards">
        {proposals.map((p) => (
          <div key={p.id} className="approval-card section-card">
            <div className="approval-card-header">
              <span
                className="impact-badge"
                style={{ backgroundColor: IMPACT_COLORS[p.estimated_impact] ?? "#9e9e9e" }}
              >
                {p.estimated_impact}
              </span>
              <strong className="approval-card-title">{p.title}</strong>
            </div>
            {p.description ? (
              <p className="approval-card-desc">{p.description}</p>
            ) : null}
            <div className="approval-card-meta">
              <span>From: {p.source_department_id.slice(0, 8)}...</span>
              <span>To: {p.target_department_ids.length} dept(s)</span>
            </div>
            <div className="approval-card-actions">
              <input
                type="text"
                className="approval-comment-input"
                placeholder="Comment (optional)"
                value={comments[p.id] ?? ""}
                onChange={(e) => setComments((prev) => ({ ...prev, [p.id]: e.target.value }))}
              />
              <button
                type="button"
                className="button small"
                disabled={approveMutation.isPending || rejectMutation.isPending}
                onClick={() => approveMutation.mutate({
                  proposalId: p.id,
                  comment: comments[p.id]?.trim() || undefined,
                })}
              >
                Approve
              </button>
              <button
                type="button"
                className="button danger small"
                disabled={approveMutation.isPending || rejectMutation.isPending}
                onClick={() => rejectMutation.mutate(p.id)}
              >
                Reject
              </button>
            </div>
            {(approveMutation.isError || rejectMutation.isError) ? (
              <p style={{ color: "var(--md-sys-color-error, red)", margin: "4px 0 0", fontSize: "12px" }}>
                Action failed. Please try again.
              </p>
            ) : null}
          </div>
        ))}
      </div>
    </section>
  );
}

// ---------------------------------------------------------------------------
// Learning Insights Section (Step 2)
// ---------------------------------------------------------------------------

function LearningInsightsSection({
  projectId,
  departments,
}: {
  projectId: string;
  departments: DepartmentOverview[];
}) {
  const insightsQuery = useQuery({
    queryKey: projectQueryKeys.learning.insights(projectId),
    queryFn: () => getLearningInsights(projectId),
    enabled: projectId.length > 0,
    refetchInterval: 30_000,
  });

  const [insightFilter, setInsightFilter] = useState<LearningInsight["insight_type"] | "all">("all");

  const insights = insightsQuery.data?.insights ?? [];
  const filtered = insightFilter === "all" ? insights : insights.filter((i) => i.insight_type === insightFilter);
  const displayed = filtered.slice(0, 10);
  const totalAgents = departments.reduce((sum, d) => sum + d.agents.length, 0);
  const totalCompletedToday = departments.reduce(
    (sum, d) => sum + d.agents.reduce((s, a) => s + a.tasks_completed_today, 0),
    0,
  );

  return (
    <section className="section-card learning-section">
      <h3 style={{ margin: "0 0 12px 0" }}>Learning Insights</h3>

      <div className="learning-stats-row">
        <div className="learning-stat">
          <span className="learning-stat-value">{String(totalAgents)}</span>
          <span className="learning-stat-label">Agents</span>
        </div>
        <div className="learning-stat">
          <span className="learning-stat-value">{String(totalCompletedToday)}</span>
          <span className="learning-stat-label">Tasks Today</span>
        </div>
        <div className="learning-stat">
          <span className="learning-stat-value">{String(insights.length)}</span>
          <span className="learning-stat-label">Insights</span>
        </div>
      </div>

      {insights.length > 0 ? (
        <div className="insight-filter-bar">
          <button type="button" className={`insight-filter-btn${insightFilter === "all" ? " active" : ""}`} onClick={() => setInsightFilter("all")}>
            All ({String(insights.length)})
          </button>
          {(Object.keys(INSIGHT_TYPE_LABELS) as Array<LearningInsight["insight_type"]>).map((key) => {
            const count = insights.filter((i) => i.insight_type === key).length;
            if (count === 0) return null;
            return (
              <button key={key} type="button" className={`insight-filter-btn${insightFilter === key ? " active" : ""}`}
                style={{ borderColor: INSIGHT_TYPE_LABELS[key].color }} onClick={() => setInsightFilter(key)}>
                {INSIGHT_TYPE_LABELS[key].label} ({String(count)})
              </button>
            );
          })}
        </div>
      ) : null}

      {insightsQuery.isPending ? (
        <p style={{ color: "#999", fontSize: "13px" }}>Loading insights...</p>
      ) : insights.length === 0 ? (
        <p style={{ color: "#999", fontSize: "13px" }}>
          No insights yet. Complete more tasks to generate learning data.
        </p>
      ) : (
        <div className="insights-list">
          {displayed.map((insight) => {
            const meta = INSIGHT_TYPE_LABELS[insight.insight_type];
            return (
              <div key={insight.id} className="insight-item">
                <span
                  className="insight-type-badge"
                  style={{ backgroundColor: meta.color }}
                >
                  {meta.label}
                </span>
                <span className="insight-description">{insight.description}</span>
                <span className="insight-evidence">
                  {String(insight.evidence_count)} evidence(s)
                </span>
              </div>
            );
          })}
          {filtered.length > 10 ? (
            <p style={{ fontSize: "12px", color: "var(--ac-ref-color-slate400, #94a3b8)", marginTop: "8px", textAlign: "center" }}>
              Showing 10 of {String(filtered.length)} insights
            </p>
          ) : null}
        </div>
      )}
    </section>
  );
}

// ---------------------------------------------------------------------------
// Sub-components
// ---------------------------------------------------------------------------

function AgentDot({ agent }: { agent: AgentOverview }) {
  return (
    <span
      title={`${agent.name} (${agent.agent_type}) - ${agent.status}${agent.current_task ? `: ${agent.current_task}` : ""}`}
      style={{
        display: "inline-block",
        width: "10px",
        height: "10px",
        borderRadius: "50%",
        backgroundColor: STATUS_COLORS[agent.status],
        marginRight: "4px",
      }}
    />
  );
}

function DeptRunningInfo({
  runningTaskCount,
  runningTaskInfos,
}: {
  runningTaskCount: number;
  runningTaskInfos: RunningTaskInfo[];
}) {
  const now = useNowTick(runningTaskCount > 0);
  const primary = runningTaskInfos[0];
  const elapsed = primary?.startedAt ? now - primary.startedAt : 0;
  const isStale = primary?.lastActivityAt ? now - primary.lastActivityAt > STALE_THRESHOLD_MS : false;
  const activityMsg = primary?.lastActivityMessage || null;

  return (
    <div className={`dept-card-running${isStale ? " stale" : ""}`}>
      <span className={`running-dot${isStale ? " stale" : ""}`} />
      <div className="dept-card-running-details">
        <span className="dept-card-running-summary">
          {String(runningTaskCount)} task{runningTaskCount !== 1 ? "s" : ""} running
          {primary && elapsed > 0 ? ` · ${formatElapsed(elapsed)}` : ""}
        </span>
        {activityMsg ? (
          <span className="dept-card-activity-msg">{activityMsg}</span>
        ) : isStale ? (
          <span className="dept-card-activity-msg stale">Waiting for response...</span>
        ) : null}
      </div>
    </div>
  );
}

interface RunningTaskInfo {
  taskId: string;
  title: string;
  startedAt: number;
  lastActivityAt: number;
  lastActivityMessage: string;
}

function DepartmentCard({
  projectId,
  department,
  onDelete,
  isDeleting,
  runningTaskCount,
  runningTaskInfos,
  isSelected,
  onToggleTarget,
  loopStatus,
  onPause,
  onResume,
  isPauseResumeLoading,
  healthAssessment,
}: {
  projectId: string;
  department: DepartmentOverview;
  onDelete: () => void;
  isDeleting: boolean;
  runningTaskCount: number;
  runningTaskInfos: RunningTaskInfo[];
  isSelected: boolean;
  onToggleTarget: (deptId: string) => void;
  loopStatus: string | undefined;
  onPause: () => void;
  onResume: () => void;
  isPauseResumeLoading: boolean;
  healthAssessment?: NodeAssessment;
}) {
  const queryClient = useQueryClient();
  const [isAgentMenuOpen, setAgentMenuOpen] = useState(false);
  const workingAgents = department.agents.filter(
    (a) => a.status === "working",
  );
  const currentAgent = department.agents[0] ?? null;
  const currentTask =
    workingAgents.length > 0 ? workingAgents[0]?.current_task : null;
  const deptLink = `/projects/${encodeURIComponent(projectId)}/departments/${encodeURIComponent(department.id)}`;

  const updateAgentMutation = useMutation({
    mutationFn: (agentType: AgentType) => {
      if (!currentAgent) {
        throw new Error("No agent assigned to this department.");
      }

      return updateAgent(projectId, department.id, currentAgent.id, {
        agent_type: agentType,
      });
    },
    onSuccess: () => {
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.dashboard.summary(projectId),
      });
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.departments.detail(projectId, department.id),
      });
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.agents.all(projectId, department.id),
      });
      setAgentMenuOpen(false);
    },
  });

  function handleCardKeyDown(event: React.KeyboardEvent<HTMLElement>) {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      onToggleTarget(department.id);
    }
  }

  return (
    <article className={`section-card dept-card${isSelected ? " selected" : ""}`}>
      <div
        className="dept-card-hitbox"
        onClick={() => onToggleTarget(department.id)}
        onKeyDown={handleCardKeyDown}
        role="button"
        tabIndex={0}
        aria-pressed={isSelected}
      >
        <div className="dept-card-header">
          <div style={{ display: "flex", alignItems: "center", gap: "8px" }}>
            <h3 style={{ margin: 0 }}>{department.name}</h3>
            {healthAssessment ? (
              <span
                className="health-indicator"
                data-tooltip={`Health: ${String(healthAssessment.health_score)}% | Velocity: ${healthAssessment.velocity.toFixed(1)}/day | Success: ${healthAssessment.success_rate.toFixed(0)}% (${String(healthAssessment.total_completed)}/${String(healthAssessment.total_completed + healthAssessment.total_failed)})`}
              >
                <span
                  className="health-dot"
                  style={{ backgroundColor: healthColor(healthAssessment.health_score) }}
                />
                <span className="trend-arrow">{trendArrow(healthAssessment.trend)}</span>
                <span className="health-stat-mini">
                  {healthAssessment.success_rate.toFixed(0)}%
                </span>
              </span>
            ) : null}
          </div>
          <div className="dept-card-header-meta">
            {isSelected ? (
              <span className="dept-card-targeted">Targeted</span>
            ) : null}
            <span className="dept-card-category">
              {formatCategory(department.category)}
            </span>
          </div>
        </div>

        <div style={{ marginBottom: "8px" }}>
          {currentAgent ? (
            <div className="dept-card-agent-block">
              <span className="dept-card-agent-label">Current agent</span>
              <button
                type="button"
                className="dept-card-agent-button"
                aria-expanded={isAgentMenuOpen}
                onClick={(event) => {
                  event.stopPropagation();
                  setAgentMenuOpen((prev) => !prev);
                }}
              >
                <span className="dept-card-agent-main">
                  <AgentDot agent={currentAgent} />
                  <span className="dept-card-agent-name">
                    {currentAgent.name}
                  </span>
                </span>
                <span className="dept-card-agent-provider">
                  {currentAgent.agent_type}
                </span>
              </button>

              {isAgentMenuOpen ? (
                <div
                  className="dept-card-agent-menu"
                  onClick={(event) => event.stopPropagation()}
                >
                  {AGENT_TYPE_OPTIONS.map((agentType) => {
                    const isActive = agentType === currentAgent.agent_type;
                    return (
                      <button
                        key={agentType}
                        type="button"
                        className={`dept-card-agent-option${isActive ? " active" : ""}`}
                        disabled={updateAgentMutation.isPending}
                        onClick={(event) => {
                          event.stopPropagation();

                          if (isActive) {
                            setAgentMenuOpen(false);
                            return;
                          }

                          updateAgentMutation.mutate(agentType);
                        }}
                      >
                        {agentType}
                      </button>
                    );
                  })}
                  {updateAgentMutation.isError ? (
                    <p className="dept-card-agent-error">
                      {updateAgentMutation.error instanceof Error
                        ? updateAgentMutation.error.message
                        : "Failed to change agent."}
                    </p>
                  ) : null}
                </div>
              ) : null}
            </div>
          ) : (
            <span className="dept-card-empty">No agents</span>
          )}
        </div>

        {currentTask ? (
          <p className="dept-card-task">Current: {currentTask}</p>
        ) : null}

        {runningTaskCount > 0 ? (
          <DeptRunningInfo
            runningTaskCount={runningTaskCount}
            runningTaskInfos={runningTaskInfos}
          />
        ) : null}

        {healthAssessment && (healthAssessment.risks.length > 0 || healthAssessment.strengths.length > 0) ? (
          <div className="dept-card-health-badges">
            {healthAssessment.risks.slice(0, 2).map((risk) => (
              <span key={risk} className="dept-health-badge risk">{risk}</span>
            ))}
            {healthAssessment.strengths.slice(0, 2).map((str) => (
              <span key={str} className="dept-health-badge strength">{str}</span>
            ))}
          </div>
        ) : null}
      </div>
      <div className="dept-card-footer">
        {loopStatus === "paused" ? (
          <button
            type="button"
            className="button small"
            onClick={(e) => { e.stopPropagation(); onResume(); }}
            disabled={isPauseResumeLoading}
          >
            Resume
          </button>
        ) : loopStatus === "running" ? (
          <button
            type="button"
            className="button secondary small"
            onClick={(e) => { e.stopPropagation(); onPause(); }}
            disabled={isPauseResumeLoading}
          >
            Pause
          </button>
        ) : null}
        <Link
          to={deptLink}
          className="button secondary small"
          style={{ textDecoration: "none" }}
        >
          Setting
        </Link>
        <button
          type="button"
          className="button danger small"
          onClick={onDelete}
          disabled={isDeleting}
        >
          {isDeleting ? "Deleting..." : "Delete"}
        </button>
      </div>
    </article>
  );
}

// ---------------------------------------------------------------------------
// Add Department Form
// ---------------------------------------------------------------------------

interface AddDepartmentFormProps {
  projectId: string;
  onClose: () => void;
}

function AddDepartmentForm({ projectId, onClose }: AddDepartmentFormProps) {
  const queryClient = useQueryClient();
  const [name, setName] = useState("");
  const [selectedCategory, setSelectedCategory] = useState("backend");
  const [customCategory, setCustomCategory] = useState("");
  const [workdir, setWorkdir] = useState("");
  const [description, setDescription] = useState("");
  const [domainType, setDomainType] = useState("development");

  const isCustom = selectedCategory === "__custom__";

  const mutation = useMutation({
    mutationFn: (data: CreateDepartmentRequest) =>
      createDepartment(projectId, data),
    onSuccess: () => {
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.dashboard.summary(projectId),
      });
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.departments.all(projectId),
      });
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.projects.all,
      });
      onClose();
    },
  });

  function handleSubmit(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();

    const trimmedName = name.trim();
    const trimmedWorkdir = workdir.trim();
    if (!trimmedName || !trimmedWorkdir) return;

    const category: DepartmentCategory = isCustom
      ? { custom: customCategory.trim() || "custom" }
      : (selectedCategory as DepartmentCategory);

    mutation.mutate({
      name: trimmedName,
      category,
      workdir: trimmedWorkdir,
      description: description.trim() || undefined,
      settings: domainType !== "development" ? {
        domain_config: {
          domain_type: domainType,
          tool_definitions: [],
          persona_templates: [],
          safety_policy: {
            max_auto_risk: 0.5,
            allow_network_access: false,
            allow_external_writes: false,
            review_required_categories: [],
          },
          knowledge_domains: [],
        },
      } : undefined,
    });
  }

  return (
    <form onSubmit={handleSubmit} className="add-dept-form section-card">
      <h4 style={{ margin: "0 0 12px 0" }}>Add Department</h4>

      <div className="add-dept-grid">
        <div className="form-field">
          <label htmlFor="dept-name">Name</label>
          <input
            id="dept-name"
            placeholder="e.g. Backend Team"
            value={name}
            onChange={(e) => setName(e.target.value)}
            required
          />
        </div>

        <div className="form-field">
          <label htmlFor="dept-category">Category</label>
          <select
            id="dept-category"
            value={selectedCategory}
            onChange={(e) => setSelectedCategory(e.target.value)}
          >
            {PRESET_CATEGORIES.map((c) => (
              <option
                key={typeof c.value === "string" ? c.value : "custom"}
                value={typeof c.value === "string" ? c.value : "__custom__"}
              >
                {c.label}
              </option>
            ))}
            <option value="__custom__">Custom...</option>
          </select>
        </div>

        <div className="form-field">
          <label htmlFor="dept-domain">Domain Type</label>
          <select
            id="dept-domain"
            value={domainType}
            onChange={(e) => setDomainType(e.target.value)}
          >
            {DOMAIN_TYPE_OPTIONS.map((opt) => (
              <option key={opt.value} value={opt.value}>
                {opt.label}
              </option>
            ))}
          </select>
        </div>

        {isCustom && (
          <div className="form-field">
            <label htmlFor="dept-custom-cat">Custom Category</label>
            <input
              id="dept-custom-cat"
              placeholder="e.g. accounting"
              value={customCategory}
              onChange={(e) => setCustomCategory(e.target.value)}
              required
            />
          </div>
        )}

        <div className="form-field" style={{ gridColumn: "1 / -1" }}>
          <label htmlFor="dept-workdir">Working Directory</label>
          <PathAutocomplete
            id="dept-workdir"
            placeholder="/Users/you/project-backend"
            value={workdir}
            onChange={setWorkdir}
            required
          />
          <span className="form-hint">
            Type a path to see directory suggestions from your filesystem
          </span>
        </div>

        <div className="form-field" style={{ gridColumn: "1 / -1" }}>
          <label htmlFor="dept-desc">Description (optional)</label>
          <input
            id="dept-desc"
            placeholder="Brief description of the department"
            value={description}
            onChange={(e) => setDescription(e.target.value)}
          />
        </div>
      </div>

      <div style={{ display: "flex", gap: "8px", marginTop: "12px" }}>
        <button
          className="button"
          type="submit"
          disabled={!name.trim() || !workdir.trim() || mutation.isPending}
        >
          {mutation.isPending ? "Creating..." : "Create Department"}
        </button>
        <button
          className="button secondary"
          type="button"
          onClick={onClose}
        >
          Cancel
        </button>
      </div>

      {mutation.isError && (
        <p style={{ color: "var(--md-sys-color-error, red)", marginTop: "8px" }}>
          {mutation.error instanceof Error
            ? mutation.error.message
            : "Failed to create department"}
        </p>
      )}
    </form>
  );
}

// ---------------------------------------------------------------------------
// Department Analytics Table (Step 4)
// ---------------------------------------------------------------------------

function DepartmentAnalyticsTable({
  analytics,
}: {
  analytics: DepartmentAnalytics[];
}) {
  if (analytics.length === 0) return null;

  return (
    <section className="section-card" style={{ marginTop: "16px" }}>
      <h3 style={{ margin: "0 0 12px 0" }}>Department Analytics</h3>
      <div style={{ overflowX: "auto" }}>
        <table style={{ width: "100%", borderCollapse: "collapse", fontSize: "13px" }}>
          <thead>
            <tr style={{ borderBottom: "1px solid var(--ac-ref-color-slate700, #334155)" }}>
              <th style={{ textAlign: "left", padding: "8px 12px" }}>Department</th>
              <th style={{ textAlign: "right", padding: "8px 12px" }}>Tasks</th>
              <th style={{ textAlign: "right", padding: "8px 12px" }}>Completed</th>
              <th style={{ textAlign: "right", padding: "8px 12px" }}>Failed</th>
              <th style={{ textAlign: "right", padding: "8px 12px" }}>Success Rate</th>
              <th style={{ textAlign: "right", padding: "8px 12px" }}>Avg Duration</th>
            </tr>
          </thead>
          <tbody>
            {analytics.map((dept) => (
              <tr key={dept.department_id} style={{ borderBottom: "1px solid var(--ac-ref-color-slate800, #1e293b)" }}>
                <td style={{ padding: "8px 12px", fontWeight: 500 }}>{dept.department_name}</td>
                <td style={{ textAlign: "right", padding: "8px 12px" }}>{String(dept.total_tasks)}</td>
                <td style={{ textAlign: "right", padding: "8px 12px", color: "#4caf50" }}>{String(dept.completed)}</td>
                <td style={{ textAlign: "right", padding: "8px 12px", color: dept.failed > 0 ? "#f44336" : undefined }}>{String(dept.failed)}</td>
                <td style={{ textAlign: "right", padding: "8px 12px", color: dept.total_tasks > 0 ? successRateColor(dept.success_rate) : undefined }}>
                  {dept.total_tasks > 0 ? `${dept.success_rate.toFixed(0)}%` : "-"}
                </td>
                <td style={{ textAlign: "right", padding: "8px 12px" }}>
                  {dept.avg_duration_sec > 0 ? formatDuration(dept.avg_duration_sec) : "-"}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </section>
  );
}

// ---------------------------------------------------------------------------
// Shared Context Section (Step 5)
// ---------------------------------------------------------------------------

const CONTEXT_TYPE_COLORS: Record<string, string> = {
  api_change: "#818cf8",
  schema_change: "#f59e0b",
  dependency_update: "#06b6d4",
  design_change: "#ec4899",
  business_rule: "#10b981",
  announcement: "#8b5cf6",
};

function contextTypeLabel(ct: SharedContext["context_type"]): string {
  if (typeof ct === "string") return ct.replace(/_/g, " ");
  return ct.custom;
}

function SharedContextSection({
  projectId,
  departments,
}: {
  projectId: string;
  departments: DepartmentOverview[];
}) {
  const [expanded, setExpanded] = useState(false);
  const [typeFilter, setTypeFilter] = useState<string>("all");
  const [expandedCards, setExpandedCards] = useState<Set<string>>(new Set());

  const deptMap = new Map(departments.map((d) => [d.id, d.name]));

  const contextsQuery = useQuery({
    queryKey: projectQueryKeys.contexts.all(projectId),
    queryFn: () => listSharedContexts(projectId),
    enabled: projectId.length > 0,
    staleTime: 30_000,
  });

  const contexts = contextsQuery.data ?? [];
  if (contexts.length === 0 && !contextsQuery.isPending) return null;

  const contextTypes = Array.from(
    new Set(
      contexts.map((c) =>
        typeof c.context_type === "string" ? c.context_type : "custom",
      ),
    ),
  );

  const filtered =
    typeFilter === "all"
      ? contexts
      : contexts.filter((c) => {
          const key = typeof c.context_type === "string" ? c.context_type : "custom";
          return key === typeFilter;
        });

  function toggleCard(id: string) {
    setExpandedCards((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  }

  return (
    <section className="section-card context-section" style={{ marginBottom: "16px" }}>
      <button
        type="button"
        className="context-section-toggle"
        onClick={() => setExpanded((p) => !p)}
      >
        <h3 style={{ margin: 0 }}>
          Shared Contexts
          <span className="context-count-badge">{String(contexts.length)}</span>
        </h3>
        <span>{expanded ? "\u25B2" : "\u25BC"}</span>
      </button>
      {expanded ? (
        <>
          {contextTypes.length > 1 ? (
            <div style={{ display: "flex", gap: "6px", marginBottom: "12px", flexWrap: "wrap" }}>
              <button
                type="button"
                className={`insight-filter-btn${typeFilter === "all" ? " active" : ""}`}
                onClick={() => setTypeFilter("all")}
              >
                All
              </button>
              {contextTypes.map((ct) => (
                <button
                  key={ct}
                  type="button"
                  className={`insight-filter-btn${typeFilter === ct ? " active" : ""}`}
                  style={{ borderColor: CONTEXT_TYPE_COLORS[ct] ?? "#64748b" }}
                  onClick={() => setTypeFilter(ct)}
                >
                  {ct.replace(/_/g, " ")}
                </button>
              ))}
            </div>
          ) : null}
          <div className="context-list">
            {contextsQuery.isPending ? <p>Loading...</p> : null}
            {filtered.map((ctx) => {
              const typeKey = typeof ctx.context_type === "string" ? ctx.context_type : "custom";
              const isExpanded = expandedCards.has(ctx.id);
              return (
                <div key={ctx.id} className="context-card" onClick={() => toggleCard(ctx.id)} style={{ cursor: "pointer" }}>
                  <div className="context-card-header">
                    <span
                      className="context-type-badge"
                      style={{ backgroundColor: CONTEXT_TYPE_COLORS[typeKey] ?? "#64748b" }}
                    >
                      {contextTypeLabel(ctx.context_type)}
                    </span>
                    <span className="context-card-time">
                      {new Date(ctx.created_at).toLocaleString()}
                    </span>
                  </div>
                  <p className="context-card-title">{ctx.title}</p>
                  {isExpanded && ctx.content ? (
                    <p style={{ fontSize: "0.8125rem", margin: "6px 0", color: "var(--ac-ref-color-slate300, #cbd5e1)", whiteSpace: "pre-wrap" }}>
                      {ctx.content}
                    </p>
                  ) : null}
                  {ctx.relevant_files.length > 0 ? (
                    isExpanded ? (
                      <div style={{ fontSize: "0.75rem", color: "var(--ac-ref-color-slate400, #94a3b8)", marginTop: "4px" }}>
                        <strong>Files:</strong>
                        {ctx.relevant_files.map((f) => (
                          <div key={f} style={{ fontFamily: "monospace", marginLeft: "8px" }}>{f}</div>
                        ))}
                      </div>
                    ) : (
                      <p className="context-card-files">
                        {String(ctx.relevant_files.length)} file(s)
                      </p>
                    )
                  ) : null}
                  {ctx.consumed_by.length > 0 ? (
                    <div className="context-card-consumers">
                      {ctx.consumed_by.map((id) => (
                        <span key={id} className="context-consumer-chip">
                          {deptMap.get(id) ?? id.slice(0, 8)}
                        </span>
                      ))}
                    </div>
                  ) : null}
                </div>
              );
            })}
          </div>
        </>
      ) : null}
    </section>
  );
}

// ---------------------------------------------------------------------------
// Health helpers (Step 7)
// ---------------------------------------------------------------------------

function healthColor(score: number): string {
  if (score >= 70) return "#4caf50";
  if (score >= 40) return "#ff9800";
  return "#f44336";
}

function trendArrow(trend: TrendDirection): string {
  if (trend === "up") return "\u2191";
  if (trend === "down") return "\u2193";
  return "\u2192";
}

// ---------------------------------------------------------------------------
// Page
// ---------------------------------------------------------------------------

export function ProjectDashboardPage() {
  const { projectId } = useParams<{ projectId: string }>();
  const safeProjectId = projectId ?? "";
  const [showAddDept, setShowAddDept] = useState(false);
  const [chatOpen, setChatOpen] = useState(true);
  const [selectedDeptIds, setSelectedDeptIds] = useState<string[]>([]);
  const queryClient = useQueryClient();

  usePageTitle("Project Dashboard");

  const deleteDeptMutation = useMutation({
    mutationFn: (deptId: string) => deleteDepartment(safeProjectId, deptId),
    onSuccess: () => {
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.dashboard.summary(safeProjectId),
      });
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.departments.all(safeProjectId),
      });
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.projects.all,
      });
    },
  });

  function handleDeleteDept(dept: DepartmentOverview) {
    if (!window.confirm(`Delete department "${dept.name}"? All agents and tasks in it will be lost.`)) {
      return;
    }
    deleteDeptMutation.mutate(dept.id);
  }

  const executionStore = useExecutionStore();

  const handleWsEvent = useCallback(
    (event: WsEvent) => {
      executionStore.handleWsEvent(event);
      if (
        event.type === "task:completed" ||
        event.type === "task:failed" ||
        event.type === "task:retrying"
      ) {
        void queryClient.invalidateQueries({
          queryKey: projectQueryKeys.dashboard.summary(safeProjectId),
        });
      }
      if (event.type === "proposal:created" || event.type === "opportunity:detected") {
        void queryClient.invalidateQueries({
          queryKey: projectQueryKeys.proposals.all(safeProjectId),
        });
        void queryClient.invalidateQueries({
          queryKey: projectQueryKeys.opportunities.all(safeProjectId),
        });
        void queryClient.invalidateQueries({
          queryKey: projectQueryKeys.opportunities.signals(safeProjectId),
        });
      }
      // D-12: Auto-invalidate alerts on new alert
      if (event.type === "alert:new") {
        void queryClient.invalidateQueries({
          queryKey: projectQueryKeys.alerts.all(safeProjectId),
        });
      }
      // I: Invalidate suggestion queries on suggestion WS events
      if (
        event.type === "suggestion:new" ||
        event.type === "suggestion:auto_executed"
      ) {
        void queryClient.invalidateQueries({
          queryKey: projectQueryKeys.suggestions.all(safeProjectId),
        });
        void queryClient.invalidateQueries({
          queryKey: projectQueryKeys.suggestions.history(safeProjectId),
        });
      }
    },
    [executionStore, queryClient, safeProjectId],
  );

  const { connectionStatus } = useProjectWebSocket(safeProjectId, { onEvent: handleWsEvent });

  const pauseMutation = useMutation({
    mutationFn: (deptId: string) => pauseDepartmentLoop(safeProjectId, deptId),
    onSuccess: () => {
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.loop.statuses(safeProjectId),
      });
    },
  });

  const resumeMutation = useMutation({
    mutationFn: (deptId: string) => resumeDepartmentLoop(safeProjectId, deptId),
    onSuccess: () => {
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.loop.statuses(safeProjectId),
      });
    },
  });

  const dashboardQuery = useQuery({
    queryKey: projectQueryKeys.dashboard.summary(safeProjectId),
    queryFn: () => getDashboardSummary(safeProjectId),
    enabled: safeProjectId.length > 0,
    refetchInterval: 10_000,
  });

  const loopStatusQuery = useQuery({
    queryKey: projectQueryKeys.loop.statuses(safeProjectId),
    queryFn: () => getLoopStatuses(safeProjectId),
    enabled: safeProjectId.length > 0,
    refetchInterval: 10_000,
  });

  useEffect(() => {
    if (loopStatusQuery.data) {
      const statuses: Record<string, string> = {};
      for (const s of loopStatusQuery.data.statuses) {
        statuses[s.department_id] = s.status;
      }
      useExecutionStore.setState({ loopStatuses: statuses });
    }
  }, [loopStatusQuery.data]);

  const proposalsQuery = useQuery({
    queryKey: projectQueryKeys.proposals.all(safeProjectId),
    queryFn: () => listProposals(safeProjectId),
    enabled: safeProjectId.length > 0,
    refetchInterval: 10_000,
  });

  const contextsQuery = useQuery({
    queryKey: projectQueryKeys.contexts.all(safeProjectId),
    queryFn: () => listSharedContexts(safeProjectId),
    enabled: safeProjectId.length > 0,
    staleTime: 30_000,
  });

  const graphQuery = useQuery({
    queryKey: projectQueryKeys.graph.detail(safeProjectId),
    queryFn: () => getProjectGraph(safeProjectId),
    enabled: safeProjectId.length > 0,
    staleTime: 60_000,
    refetchInterval: 60_000,
  });

  // Build dept → NodeAssessment map from graph data
  const deptHealthMap: Record<string, NodeAssessment> = {};
  if (graphQuery.data?.nodes) {
    for (const node of graphQuery.data.nodes) {
      if (node.node_type === "department") {
        deptHealthMap[node.id] = node.assessment;
      }
    }
  }

  if (!safeProjectId) {
    return (
      <PageShell title="Project Dashboard">
        <p>Invalid project ID.</p>
      </PageShell>
    );
  }

  if (dashboardQuery.isPending) {
    return (
      <PageShell title="Project Dashboard">
        <p>Loading dashboard...</p>
      </PageShell>
    );
  }

  if (dashboardQuery.isError) {
    return (
      <PageShell title="Project Dashboard">
        <p style={{ color: "var(--md-sys-color-error, red)" }}>
          Failed to load dashboard.
        </p>
      </PageShell>
    );
  }

  const summary = dashboardQuery.data;
  const pendingProposals = proposalsQuery.data?.filter(
    (p) => p.status === "pending",
  ) ?? [];
  const pendingCount = pendingProposals.length || summary.pending_proposals;

  // Compute derived stats
  const totalAgents = summary.departments.reduce((sum, d) => sum + d.agents.length, 0);
  const workingAgents = summary.departments.reduce(
    (sum, d) => sum + d.agents.filter((a) => a.status === "working").length,
    0,
  );
  const totalTasks = summary.total_tasks ?? summary.active_tasks + summary.completed_tasks_today;
  const failedTasks = summary.failed_tasks ?? 0;
  const successRate = summary.success_rate ?? 0;
  const departmentAnalytics = summary.department_analytics ?? [];
  const autonomyLevel: AutonomyLevel = (summary.project.settings?.autonomy_level ?? 0) as AutonomyLevel;

  function toggleTargetDepartment(deptId: string) {
    setSelectedDeptIds((prev) => {
      if (prev.includes(deptId)) {
        return prev.filter((id) => id !== deptId);
      }
      return [...prev, deptId];
    });
    setChatOpen(true);
  }

  function clearTargetDepartments() {
    setSelectedDeptIds([]);
  }

  return (
    <>
    <ChatOverlay
      projectId={safeProjectId}
      departments={summary.departments}
      isOpen={chatOpen}
      onToggle={() => setChatOpen((prev) => !prev)}
      selectedDeptIds={selectedDeptIds}
      onToggleDept={toggleTargetDepartment}
      onClearTargets={clearTargetDepartments}
    />
    <PageShell
      title={summary.project.name}
      description={AUTONOMY_LABELS[autonomyLevel].description}
      actions={
        <div style={{ display: "flex", gap: "6px", alignItems: "center" }}>
          <span
            className="ws-connection-dot"
            data-status={connectionStatus}
            title={`WebSocket: ${connectionStatus}`}
          />
          <AutonomyLevelSelector
            projectId={safeProjectId}
            currentLevel={autonomyLevel}
          />
          <button
            className="icon-action-btn"
            onClick={() => setShowAddDept((prev) => !prev)}
            data-tooltip={showAddDept ? "Cancel" : "Add Department"}
          >
            {showAddDept ? "\u2715" : "\u002B"}
          </button>
          <Link
            to={`/projects/${encodeURIComponent(safeProjectId)}/graph`}
            className="icon-action-btn"
            data-tooltip="Graph"
          >
            {"\u{1F310}"}
          </Link>
          <Link
            to={`/projects/${encodeURIComponent(safeProjectId)}/kanban`}
            className="icon-action-btn"
            data-tooltip="Kanban"
          >
            {"\u{1F4CB}"}
          </Link>
          <Link
            to={`/projects/${encodeURIComponent(safeProjectId)}/learning`}
            className="icon-action-btn"
            data-tooltip="Learning"
          >
            {"\u{1F9E0}"}
          </Link>
          <Link
            to={`/projects/${encodeURIComponent(safeProjectId)}/proposals`}
            className="icon-action-btn"
            data-tooltip={`Proposals (${String(pendingCount)})`}
          >
            {"\u{1F4E5}"}
            {pendingCount > 0 ? (
              <span className="icon-action-badge">{String(pendingCount)}</span>
            ) : null}
          </Link>
          <Link
            to={`/projects/${encodeURIComponent(safeProjectId)}/integrations`}
            className="icon-action-btn"
            data-tooltip="Integrations"
          >
            {"\uD83D\uDD0C"}
          </Link>
          <Link
            to={`/projects/${encodeURIComponent(safeProjectId)}/evolution`}
            className="nav-pill"
            title="Self-Evolution"
          >
            Evolution
          </Link>
          <Link
            to={`/projects/${encodeURIComponent(safeProjectId)}/settings`}
            className="icon-action-btn"
            data-tooltip="Settings"
          >
            {"\u2699"}
          </Link>
          <NotificationCenter projectId={safeProjectId} />
        </div>
      }
    >
      {/* Summary Cards */}
      <SummaryCards
        projectId={safeProjectId}
        activeTasks={summary.active_tasks}
        completedToday={summary.completed_tasks_today}
        totalTasks={totalTasks}
        failedTasks={failedTasks}
        totalAgents={totalAgents}
        workingAgents={workingAgents}
        pendingProposals={pendingCount}
        successRate={successRate}
        contextCount={contextsQuery.data?.length ?? 0}
        proposalCount={proposalsQuery.data?.length ?? 0}
      />

      {/* Impact Alerts */}
      <ImpactAlerts />

      {/* Waiting Tasks — Agent Questions */}
      <WaitingTasksSection projectId={safeProjectId} />

      {/* Activity Feed */}
      <ActivityFeed />

      {/* Approval Gate */}
      <ApprovalGateSection
        projectId={safeProjectId}
        proposals={pendingProposals}
        autonomyLevel={autonomyLevel}
      />

      <SuggestionInbox projectId={safeProjectId} />

      <DevelopmentOpportunitiesPanel
        projectId={safeProjectId}
        departments={summary.departments}
        scanConfig={summary.project.settings?.opportunity_scan}
        scanStatus={summary.opportunity_scan_status}
      />

      {/* Shared Contexts */}
      <SharedContextSection projectId={safeProjectId} departments={summary.departments} />

      {/* Collaboration Flow Timeline */}
      <CollaborationFlow projectId={safeProjectId} />

      {/* Add Department Form */}
      {showAddDept && (
        <section style={{ marginBottom: "16px" }}>
          <AddDepartmentForm
            projectId={safeProjectId}
            onClose={() => setShowAddDept(false)}
          />
        </section>
      )}

      {/* Department Grid */}
      <section>
        {summary.departments.length === 0 && !showAddDept ? (
          <div
            className="section-card"
            style={{ textAlign: "center", padding: "40px 20px" }}
          >
            <p style={{ margin: "0 0 12px 0" }}>
              No departments yet. Add departments to get started.
            </p>
            <button
              className="button"
              onClick={() => setShowAddDept(true)}
            >
              + Add First Department
            </button>
          </div>
        ) : (
          <div className="dept-grid">
            {summary.departments.map((dept) => {
              const deptTasks = Object.entries(
                executionStore.runningTasks,
              ).filter(([, t]) => t.deptId === dept.id);
              const runningTaskInfos: RunningTaskInfo[] = deptTasks.map(
                ([taskId, t]) => ({
                  taskId,
                  title: t.title,
                  startedAt: t.startedAt,
                  lastActivityAt: t.lastActivityAt,
                  lastActivityMessage: t.lastActivityMessage,
                }),
              );
              return (
                <DepartmentCard
                  key={dept.id}
                  projectId={safeProjectId}
                  department={dept}
                  onDelete={() => handleDeleteDept(dept)}
                  isDeleting={
                    deleteDeptMutation.isPending &&
                    deleteDeptMutation.variables === dept.id
                  }
                  runningTaskCount={deptTasks.length}
                  runningTaskInfos={runningTaskInfos}
                  isSelected={selectedDeptIds.includes(dept.id)}
                  onToggleTarget={toggleTargetDepartment}
                  loopStatus={executionStore.loopStatuses[dept.id]}
                  onPause={() => pauseMutation.mutate(dept.id)}
                  onResume={() => resumeMutation.mutate(dept.id)}
                  isPauseResumeLoading={pauseMutation.isPending || resumeMutation.isPending}
                  healthAssessment={deptHealthMap[dept.id]}
                />
              );
            })}
          </div>
        )}
      </section>

      {/* Department Analytics with Chart */}
      <DepartmentAnalyticsTable analytics={departmentAnalytics} />

      {/* Department Success Rate Chart (CSS-based) */}
      {departmentAnalytics.length > 0 ? (
        <section className="section-card" style={{ marginTop: "16px" }}>
          <h3 style={{ margin: "0 0 12px 0" }}>Department Performance</h3>
          <div style={{ display: "flex", flexDirection: "column", gap: "10px" }}>
            {departmentAnalytics.map((dept) => (
              <div key={dept.department_id}>
                <div style={{ display: "flex", justifyContent: "space-between", fontSize: "0.8125rem", marginBottom: "4px" }}>
                  <span>{dept.department_name}</span>
                  <span style={{ color: dept.total_tasks > 0 ? successRateColor(dept.success_rate) : undefined }}>
                    {dept.total_tasks > 0 ? `${dept.success_rate.toFixed(0)}%` : "-"}
                    {dept.avg_duration_sec > 0 ? ` (avg ${formatDuration(dept.avg_duration_sec)})` : ""}
                  </span>
                </div>
                <div style={{ height: "8px", borderRadius: "4px", background: "rgba(255,255,255,0.06)", overflow: "hidden" }}>
                  <div
                    style={{
                      height: "100%",
                      width: `${dept.total_tasks > 0 ? dept.success_rate : 0}%`,
                      borderRadius: "4px",
                      background: dept.total_tasks > 0 ? successRateColor(dept.success_rate) : "#475569",
                      transition: "width 0.3s ease",
                    }}
                  />
                </div>
              </div>
            ))}
          </div>
        </section>
      ) : null}

      {/* Autonomy Dashboard */}
      <AutonomyDashboard
        projectId={safeProjectId}
        currentLevel={autonomyLevel}
        summary={summary}
        pendingProposals={pendingCount}
      />

      {/* Execution History */}
      <ExecutionTimeline projectId={safeProjectId} />

      {/* Learning Insights */}
      <LearningInsightsSection
        projectId={safeProjectId}
        departments={summary.departments}
      />

      {/* Operations Summary */}
      <OperationsSummary projectId={safeProjectId} />

      {/* Cost & Performance Analytics */}
      <CollapsibleSection title="Cost Dashboard">
        <CostDashboard projectId={safeProjectId} />
      </CollapsibleSection>

      <CollapsibleSection title="Performance Metrics">
        <PerformanceMetrics projectId={safeProjectId} />
      </CollapsibleSection>

      <CollapsibleSection title="Model Routing">
        <ModelRoutingDashboard projectId={safeProjectId} />
      </CollapsibleSection>

      <CollapsibleSection title="Shadow Mode">
        <ShadowDashboard projectId={safeProjectId} />
      </CollapsibleSection>

      <CollapsibleSection title="A/B Experiments">
        <ExperimentPanel projectId={safeProjectId} />
      </CollapsibleSection>

      <CollapsibleSection title="Budget Management">
        <BudgetPanel projectId={safeProjectId} />
      </CollapsibleSection>

      <CollapsibleSection title="Benchmarks">
        <BenchmarkResults projectId={safeProjectId} />
      </CollapsibleSection>

      <CollapsibleSection title="Agent Workload">
        <AgentWorkloadPanel
          projectId={safeProjectId}
          departments={summary.departments.map((d) => ({ id: d.id, name: d.name }))}
        />
      </CollapsibleSection>

      <CollapsibleSection title="Alerts &amp; Anomaly Detection">
        <AlertPanel projectId={safeProjectId} />
      </CollapsibleSection>

      <CollapsibleSection title="Workflow Templates">
        <WorkflowTemplatePanel
          projectId={safeProjectId}
          departments={summary.departments}
        />
      </CollapsibleSection>

      <CollapsibleSection title="Health Reports">
        <HealthReportPanel projectId={safeProjectId} />
      </CollapsibleSection>

      {/* Spacer so content isn't hidden behind the fixed ChatOverlay */}
      <div style={{ height: "140px" }} aria-hidden />

    </PageShell>
    </>
  );
}
