import { useQuery, useMutation, useQueryClient } from "@tanstack/react-query";
import { useParams, Link } from "react-router-dom";
import { useState } from "react";

import {
  listProposals,
  approveProposal,
  rejectProposal,
  listDepartments,
  listTasks,
  getAutonomyAudit,
} from "@/shared/api/project-api";
import { projectQueryKeys } from "@/shared/api/project-query-keys";
import type {
  Department,
  Impact,
  Task,
} from "@/shared/types/project-types";
import { PageShell } from "@/shared/ui/components/page-shell";
import { usePageTitle } from "@/shared/ui/hooks/use-page-title";
import {
  OPPORTUNITY_CATEGORY_LABELS,
  OPPORTUNITY_EFFORT_LABELS,
  OPPORTUNITY_KIND_LABELS,
  OPPORTUNITY_ORIGIN_LABELS,
  buildProposalReviewSummary,
  formatPercent,
  formatSignalMetric,
  getProposalCategory,
  getProposalConfidence,
  getProposalEffort,
  getProposalKind,
  getProposalOrigin,
  getProposalRisk,
  getProposalTaskCount,
} from "../model/opportunity-metadata";

const IMPACT_COLORS: Record<Impact, string> = {
  critical: "#d32f2f",
  high: "#f57c00",
  medium: "#fbc02d",
  low: "#4caf50",
};

const IMPACT_BG_COLORS: Record<Impact, string> = {
  critical: "#ffebee",
  high: "#fff3e0",
  medium: "#fffde7",
  low: "#e8f5e9",
};

const STATUS_COLORS: Record<string, string> = {
  pending: "#ff9800",
  approved: "#4caf50",
  rejected: "#f44336",
  in_progress: "#2196f3",
  completed: "#4caf50",
  failed: "#f44336",
};

function formatTimestamp(iso: string | null): string {
  if (!iso) return "-";
  return new Date(iso).toLocaleString();
}

function MetaPill({
  label,
  tone = "neutral",
}: {
  label: string;
  tone?: "neutral" | "accent" | "warning";
}) {
  const palette =
    tone === "accent"
      ? { color: "#1565c0", background: "#e3f2fd" }
      : tone === "warning"
        ? { color: "#b45309", background: "#fef3c7" }
        : { color: "#94a3b8", background: "rgba(148, 163, 184, 0.12)" };

  return (
    <span
      style={{
        fontSize: "0.6875rem",
        fontWeight: 600,
        padding: "2px 8px",
        borderRadius: "999px",
        color: palette.color,
        background: palette.background,
      }}
    >
      {label}
    </span>
  );
}

function SummaryMetric({
  label,
  value,
}: {
  label: string;
  value: string;
}) {
  return (
    <div
      style={{
        padding: "10px 12px",
        borderRadius: "8px",
        background: "rgba(255,255,255,0.04)",
      }}
    >
      <strong
        style={{
          display: "block",
          fontSize: "0.75rem",
          color: "var(--ac-ref-color-slate400, #94a3b8)",
          marginBottom: "4px",
        }}
      >
        {label}
      </strong>
      <span style={{ fontSize: "0.9375rem" }}>{value}</span>
    </div>
  );
}

export function ProposalDetailPage() {
  const { projectId, proposalId } = useParams<{
    projectId: string;
    proposalId: string;
  }>();
  const safeProjectId = projectId ?? "";
  const safeProposalId = proposalId ?? "";
  const queryClient = useQueryClient();
  const [comment, setComment] = useState("");

  usePageTitle("Proposal Detail");

  const proposalsQuery = useQuery({
    queryKey: projectQueryKeys.proposals.all(safeProjectId),
    queryFn: () => listProposals(safeProjectId),
    enabled: safeProjectId.length > 0,
  });

  const deptsQuery = useQuery({
    queryKey: projectQueryKeys.departments.all(safeProjectId),
    queryFn: () => listDepartments(safeProjectId),
    enabled: safeProjectId.length > 0,
  });

  const proposal = proposalsQuery.data?.find(
    (p) => p.id === safeProposalId,
  );

  // Fetch tasks from target departments to show related work
  const targetDeptId = proposal?.target_department_ids[0] ?? "";
  const relatedTasksQuery = useQuery({
    queryKey: projectQueryKeys.tasks.all(safeProjectId, targetDeptId),
    queryFn: () => listTasks(safeProjectId, targetDeptId),
    enabled:
      safeProjectId.length > 0 &&
      targetDeptId.length > 0 &&
      proposal?.status !== "pending",
  });

  const departments = deptsQuery.data ?? [];
  const deptMap = new Map(departments.map((d) => [d.id, d]));

  const approveMutation = useMutation({
    mutationFn: () =>
      approveProposal(safeProjectId, safeProposalId, {
        comment: comment.trim() || undefined,
      }),
    onSuccess: () => {
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.proposals.all(safeProjectId),
      });
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.dashboard.summary(safeProjectId),
      });
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.opportunities.all(safeProjectId),
      });
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.opportunities.signals(safeProjectId),
      });
    },
  });

  const rejectMutation = useMutation({
    mutationFn: () => rejectProposal(safeProjectId, safeProposalId),
    onSuccess: () => {
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.proposals.all(safeProjectId),
      });
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.dashboard.summary(safeProjectId),
      });
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.opportunities.all(safeProjectId),
      });
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.opportunities.signals(safeProjectId),
      });
    },
  });

  const isPending = approveMutation.isPending || rejectMutation.isPending;

  if (!safeProjectId || !safeProposalId) {
    return (
      <PageShell title="Proposal Detail">
        <p>Invalid proposal ID.</p>
      </PageShell>
    );
  }

  if (proposalsQuery.isPending) {
    return (
      <PageShell title="Proposal Detail">
        <p>Loading proposal...</p>
      </PageShell>
    );
  }

  if (!proposal) {
    return (
      <PageShell title="Proposal Detail">
        <p style={{ color: "var(--md-sys-color-error, red)" }}>
          Proposal not found.
        </p>
      </PageShell>
    );
  }

  // Fetch autonomy audit decisions for this proposal
  const auditQuery = useQuery({
    queryKey: projectQueryKeys.autonomy.audit(safeProjectId),
    queryFn: () => getAutonomyAudit(safeProjectId, 100),
    enabled: safeProjectId.length > 0,
  });

  const proposalAudit = (auditQuery.data ?? []).filter((d) => {
    const dt = d.decision_type as Record<string, unknown>;
    return dt.proposal_id === safeProposalId;
  });

  const sourceDept = deptMap.get(proposal.source_department_id);
  const targetDepts = proposal.target_department_ids
    .map((id) => deptMap.get(id))
    .filter(Boolean) as Department[];
  const relatedTasks: Task[] = relatedTasksQuery.data ?? [];
  const proposalTasks = relatedTasks.filter(
    (t) => t.proposal_id === proposal.id,
  );
  const proposalKind = getProposalKind(proposal);
  const proposalCategory = getProposalCategory(proposal);
  const proposalOrigin = getProposalOrigin(proposal);
  const proposalEffort = getProposalEffort(proposal);
  const proposalConfidence = getProposalConfidence(proposal);
  const proposalRisk = getProposalRisk(proposal);
  const proposalSignals = proposal.source_signals ?? [];

  return (
    <PageShell
      title="Proposal Detail"
      actions={
        <div style={{ display: "flex", gap: "8px" }}>
          <Link
            to={`/projects/${encodeURIComponent(safeProjectId)}/proposals`}
            className="button secondary"
            style={{ textDecoration: "none" }}
          >
            Back to Proposals
          </Link>
        </div>
      }
    >
      <div className="section-card" style={{ marginBottom: "16px" }}>
        <div
          style={{
            display: "flex",
            alignItems: "center",
            gap: "12px",
            marginBottom: "16px",
            flexWrap: "wrap",
          }}
        >
          <span
            style={{
              fontSize: "0.75rem",
              fontWeight: 600,
              padding: "4px 10px",
              borderRadius: "4px",
              color: IMPACT_COLORS[proposal.estimated_impact],
              backgroundColor: IMPACT_BG_COLORS[proposal.estimated_impact],
              textTransform: "uppercase",
            }}
          >
            {proposal.estimated_impact} impact
          </span>
          <span
            style={{
              fontSize: "0.75rem",
              fontWeight: 600,
              padding: "4px 10px",
              borderRadius: "4px",
              color: "#fff",
              backgroundColor: STATUS_COLORS[proposal.status] ?? "#9e9e9e",
              textTransform: "uppercase",
            }}
          >
            {proposal.status}
          </span>
          <MetaPill label={OPPORTUNITY_KIND_LABELS[proposalKind]} />
          <MetaPill label={OPPORTUNITY_CATEGORY_LABELS[proposalCategory]} />
          <MetaPill label={OPPORTUNITY_ORIGIN_LABELS[proposalOrigin]} />
          <MetaPill label={OPPORTUNITY_EFFORT_LABELS[proposalEffort]} />
          {proposal.cli_enriched ? <MetaPill label="CLI Enriched" tone="accent" /> : null}
          {proposal.requires_user_review ? <MetaPill label="Review Required" tone="warning" /> : null}
          {proposal.user_comment?.startsWith("Auto-approved") ? (
            <MetaPill label="Auto-approved" tone="accent" />
          ) : null}
        </div>

        <h2 style={{ margin: "0 0 8px 0" }}>{proposal.title}</h2>
        <p
          style={{
            margin: "0 0 12px 0",
            fontSize: "0.9375rem",
            color: "var(--md-sys-color-on-surface, #e2e8f0)",
            lineHeight: 1.6,
          }}
        >
          {proposal.description}
        </p>

        {proposal.reason ? (
          <div
            style={{
              padding: "10px 14px",
              borderRadius: "8px",
              backgroundColor: "rgba(255,255,255,0.04)",
              marginBottom: "12px",
            }}
          >
            <strong
              style={{
                fontSize: "0.75rem",
                color: "var(--ac-ref-color-slate400, #94a3b8)",
                textTransform: "uppercase",
              }}
            >
              Reason
            </strong>
            <p
              style={{
                margin: "4px 0 0 0",
                fontSize: "0.875rem",
              }}
            >
              {proposal.reason}
            </p>
          </div>
        ) : null}

        <div
          style={{
            display: "grid",
            gridTemplateColumns: "repeat(auto-fit, minmax(160px, 1fr))",
            gap: "12px",
            marginBottom: "12px",
          }}
        >
          <SummaryMetric label="Confidence" value={formatPercent(proposalConfidence)} />
          <SummaryMetric label="Risk" value={formatPercent(proposalRisk)} />
          <SummaryMetric label="Suggested Tasks" value={String(getProposalTaskCount(proposal))} />
          <SummaryMetric label="Review Summary" value={buildProposalReviewSummary(proposal)} />
        </div>

        {proposal.execution_plan_summary ? (
          <div
            style={{
              padding: "10px 14px",
              borderRadius: "8px",
              backgroundColor: "rgba(255,255,255,0.04)",
              marginBottom: "12px",
            }}
          >
            <strong
              style={{
                fontSize: "0.75rem",
                color: "var(--ac-ref-color-slate400, #94a3b8)",
                textTransform: "uppercase",
              }}
            >
              Execution Plan Summary
            </strong>
            <p style={{ margin: "4px 0 0 0", fontSize: "0.875rem", lineHeight: 1.6 }}>
              {proposal.execution_plan_summary}
            </p>
          </div>
        ) : null}

        {proposalSignals.length > 0 ? (
          <div
            style={{
              padding: "10px 14px",
              borderRadius: "8px",
              backgroundColor: "rgba(255,255,255,0.04)",
              marginBottom: "12px",
            }}
          >
            <strong
              style={{
                fontSize: "0.75rem",
                color: "var(--ac-ref-color-slate400, #94a3b8)",
                textTransform: "uppercase",
              }}
            >
              Detection Signals
            </strong>
            <div style={{ display: "flex", flexDirection: "column", gap: "8px", marginTop: "8px" }}>
              {proposalSignals.map((signal, index) => (
                <div
                  key={`${signal.signal_type}-${signal.summary}-${index}`}
                  style={{
                    padding: "10px 12px",
                    borderRadius: "8px",
                    background: "rgba(148, 163, 184, 0.08)",
                  }}
                >
                  <div style={{ display: "flex", gap: "8px", flexWrap: "wrap", alignItems: "center", marginBottom: "4px" }}>
                    <span
                      style={{
                        fontSize: "0.6875rem",
                        fontWeight: 700,
                        color: IMPACT_COLORS[signal.severity],
                        textTransform: "uppercase",
                      }}
                    >
                      {signal.severity}
                    </span>
                    <MetaPill label={signal.signal_type} />
                    <MetaPill label={OPPORTUNITY_CATEGORY_LABELS[signal.suggested_category]} />
                    {formatSignalMetric(signal) ? <MetaPill label={formatSignalMetric(signal) ?? ""} /> : null}
                  </div>
                  <div style={{ fontSize: "0.8125rem", lineHeight: 1.5 }}>{signal.summary}</div>
                </div>
              ))}
            </div>
          </div>
        ) : null}

        <div
          style={{
            display: "grid",
            gridTemplateColumns: "1fr 1fr",
            gap: "12px",
            fontSize: "0.8125rem",
          }}
        >
          <div>
            <strong
              style={{
                display: "block",
                fontSize: "0.75rem",
                color: "var(--ac-ref-color-slate400, #94a3b8)",
                marginBottom: "4px",
              }}
            >
              Source Department
            </strong>
            {sourceDept ? (
              <Link
                to={`/projects/${encodeURIComponent(safeProjectId)}/departments/${encodeURIComponent(sourceDept.id)}`}
                style={{ color: "#818cf8" }}
              >
                {sourceDept.name}
              </Link>
            ) : (
              <span>{proposal.source_department_id.slice(0, 12)}...</span>
            )}
            <div
              style={{
                fontSize: "0.75rem",
                color: "var(--ac-ref-color-slate400, #94a3b8)",
                marginTop: "2px",
              }}
            >
              Agent: {proposal.source_agent_id.slice(0, 12)}...
            </div>
          </div>

          <div>
            <strong
              style={{
                display: "block",
                fontSize: "0.75rem",
                color: "var(--ac-ref-color-slate400, #94a3b8)",
                marginBottom: "4px",
              }}
            >
              Target Department(s)
            </strong>
            {targetDepts.length > 0
              ? targetDepts.map((d) => (
                  <Link
                    key={d.id}
                    to={`/projects/${encodeURIComponent(safeProjectId)}/departments/${encodeURIComponent(d.id)}`}
                    style={{
                      color: "#818cf8",
                      display: "block",
                      marginBottom: "2px",
                    }}
                  >
                    {d.name}
                  </Link>
                ))
              : proposal.target_department_ids.map((id) => (
                  <span key={id} style={{ display: "block" }}>
                    {id.slice(0, 12)}...
                  </span>
                ))}
          </div>

          <div>
            <strong
              style={{
                display: "block",
                fontSize: "0.75rem",
                color: "var(--ac-ref-color-slate400, #94a3b8)",
                marginBottom: "4px",
              }}
            >
              Created
            </strong>
            {formatTimestamp(proposal.created_at)}
          </div>

          <div>
            <strong
              style={{
                display: "block",
                fontSize: "0.75rem",
                color: "var(--ac-ref-color-slate400, #94a3b8)",
                marginBottom: "4px",
              }}
            >
              Reviewed
            </strong>
            {formatTimestamp(proposal.reviewed_at)}
          </div>
        </div>

        {proposal.user_comment ? (
          <div
            style={{
              marginTop: "12px",
              padding: "10px 14px",
              borderRadius: "8px",
              backgroundColor: "rgba(255,255,255,0.04)",
            }}
          >
            <strong
              style={{
                fontSize: "0.75rem",
                color: "var(--ac-ref-color-slate400, #94a3b8)",
                textTransform: "uppercase",
              }}
            >
              Review Comment
            </strong>
            <p style={{ margin: "4px 0 0 0", fontSize: "0.875rem" }}>
              {proposal.user_comment}
            </p>
          </div>
        ) : null}
      </div>

      {/* Action buttons for pending proposals */}
      {proposal.status === "pending" ? (
        <div className="section-card" style={{ marginBottom: "16px" }}>
          <h3 style={{ margin: "0 0 12px 0" }}>Review</h3>
          <div
            style={{
              padding: "10px 12px",
              borderRadius: "8px",
              background: "rgba(255,255,255,0.04)",
              marginBottom: "12px",
              fontSize: "0.8125rem",
              color: "var(--ac-ref-color-slate400, #94a3b8)",
            }}
          >
            Approval will create {String(getProposalTaskCount(proposal))} executable task(s).
            {proposal.target_department_ids.length > 0
              ? ` Targets: ${proposal.target_department_ids.join(", ")}`
              : ""}
          </div>
          <textarea
            placeholder="Add a comment (optional)"
            value={comment}
            onChange={(e) => setComment(e.target.value)}
            rows={3}
            style={{
              width: "100%",
              padding: "10px",
              borderRadius: "8px",
              border:
                "1px solid var(--ac-ref-color-slate700, #334155)",
              background: "var(--ac-ref-color-slate900, #0f172a)",
              color: "inherit",
              fontSize: "0.875rem",
              resize: "vertical",
              marginBottom: "12px",
            }}
          />
          <div style={{ display: "flex", gap: "8px" }}>
            <button
              className="button"
              onClick={() => approveMutation.mutate()}
              disabled={isPending}
              style={{
                backgroundColor: "#4caf50",
                color: "#fff",
                border: "none",
              }}
            >
              {approveMutation.isPending ? "Approving..." : "Approve"}
            </button>
            <button
              className="button"
              onClick={() => rejectMutation.mutate()}
              disabled={isPending}
              style={{
                backgroundColor: "#f44336",
                color: "#fff",
                border: "none",
              }}
            >
              {rejectMutation.isPending ? "Rejecting..." : "Reject"}
            </button>
          </div>

          {approveMutation.isError || rejectMutation.isError ? (
            <p
              style={{
                color: "var(--md-sys-color-error, red)",
                marginTop: "8px",
              }}
            >
              Action failed. Please try again.
            </p>
          ) : null}
        </div>
      ) : null}

      {/* Related Tasks (Diff Preview) */}
      {proposalTasks.length > 0 ? (
        <div className="section-card" style={{ marginBottom: "16px" }}>
          <h3 style={{ margin: "0 0 12px 0" }}>
            Related Tasks ({String(proposalTasks.length)})
          </h3>
          <div style={{ display: "flex", flexDirection: "column", gap: "8px" }}>
            {proposalTasks.map((task) => {
              const statusColor =
                task.status === "completed"
                  ? "#4caf50"
                  : task.status === "failed"
                    ? "#f44336"
                    : task.status === "running"
                      ? "#2196f3"
                      : "#9e9e9e";
              return (
                <div
                  key={task.id}
                  style={{
                    padding: "12px",
                    borderRadius: "8px",
                    background: "rgba(255,255,255,0.03)",
                    borderLeft: `3px solid ${statusColor}`,
                  }}
                >
                  <div
                    style={{
                      display: "flex",
                      alignItems: "center",
                      gap: "8px",
                      marginBottom: "6px",
                    }}
                  >
                    <span
                      style={{
                        fontSize: "0.6875rem",
                        fontWeight: 600,
                        padding: "2px 6px",
                        borderRadius: "4px",
                        color: "#fff",
                        backgroundColor: statusColor,
                        textTransform: "uppercase",
                      }}
                    >
                      {task.status}
                    </span>
                    <strong style={{ fontSize: "0.875rem" }}>
                      {task.title}
                    </strong>
                  </div>

                  {task.result ? (
                    <div style={{ marginTop: "8px" }}>
                      <p
                        style={{
                          margin: "0 0 6px 0",
                          fontSize: "0.8125rem",
                        }}
                      >
                        {task.result.summary}
                      </p>
                      {task.result.files_changed.length > 0 ? (
                        <div
                          style={{
                            fontSize: "0.75rem",
                            color: "var(--ac-ref-color-slate400, #94a3b8)",
                          }}
                        >
                          <strong>Files changed:</strong>
                          <div
                            style={{
                              marginTop: "4px",
                              fontFamily: "monospace",
                              fontSize: "0.6875rem",
                              display: "flex",
                              flexDirection: "column",
                              gap: "2px",
                            }}
                          >
                            {task.result.files_changed.map((f) => (
                              <span key={f} style={{ color: "#818cf8" }}>
                                {f}
                              </span>
                            ))}
                          </div>
                        </div>
                      ) : null}
                      {task.result.stdout_excerpt ? (
                        <pre
                          style={{
                            marginTop: "8px",
                            padding: "8px",
                            borderRadius: "6px",
                            background:
                              "var(--ac-ref-color-slate900, #0f172a)",
                            fontSize: "0.6875rem",
                            overflow: "auto",
                            maxHeight: "200px",
                            whiteSpace: "pre-wrap",
                          }}
                        >
                          {task.result.stdout_excerpt}
                        </pre>
                      ) : null}
                    </div>
                  ) : null}
                </div>
              );
            })}
          </div>
        </div>
      ) : proposal.status !== "pending" &&
        !relatedTasksQuery.isPending ? (
        <div className="section-card" style={{ marginBottom: "16px" }}>
          <h3 style={{ margin: "0 0 8px 0" }}>Related Tasks</h3>
          <p
            style={{
              color: "var(--ac-ref-color-slate400, #94a3b8)",
              fontSize: "0.875rem",
            }}
          >
            No tasks created from this proposal yet.
          </p>
        </div>
      ) : null}

      {/* Autonomy Audit Timeline */}
      {proposalAudit.length > 0 ? (
        <div className="section-card" style={{ marginBottom: "16px" }}>
          <h3 style={{ margin: "0 0 12px 0" }}>
            Autonomy Decision Timeline ({String(proposalAudit.length)})
          </h3>
          <div style={{ display: "flex", flexDirection: "column", gap: "8px" }}>
            {proposalAudit.map((decision) => {
              const dt = decision.decision_type as Record<string, unknown>;
              const decisionLabel = String(dt.type ?? "unknown").replace(/([A-Z])/g, " $1").trim();
              const outcomeColor =
                decision.outcome === "success"
                  ? "#4caf50"
                  : decision.outcome === "failed"
                    ? "#f44336"
                    : "#ff9800";
              return (
                <div
                  key={decision.id}
                  style={{
                    padding: "10px 14px",
                    borderRadius: "8px",
                    background: "rgba(255,255,255,0.03)",
                    borderLeft: `3px solid ${outcomeColor}`,
                  }}
                >
                  <div
                    style={{
                      display: "flex",
                      alignItems: "center",
                      gap: "8px",
                      marginBottom: "4px",
                    }}
                  >
                    <span
                      style={{
                        fontSize: "0.6875rem",
                        fontWeight: 600,
                        padding: "2px 6px",
                        borderRadius: "4px",
                        color: "#fff",
                        backgroundColor: outcomeColor,
                        textTransform: "uppercase",
                      }}
                    >
                      {decision.outcome}
                    </span>
                    <span style={{ fontSize: "0.8125rem", fontWeight: 600 }}>
                      {decisionLabel}
                    </span>
                    <span
                      style={{
                        fontSize: "0.6875rem",
                        color: "var(--ac-ref-color-slate400, #94a3b8)",
                        marginLeft: "auto",
                      }}
                    >
                      L{String(decision.autonomy_level)}
                    </span>
                  </div>
                  <div
                    style={{
                      fontSize: "0.75rem",
                      color: "var(--ac-ref-color-slate400, #94a3b8)",
                    }}
                  >
                    {formatTimestamp(decision.timestamp)}
                    {dt.risk_score != null ? (
                      <span style={{ marginLeft: "12px" }}>
                        Risk: {String((dt.risk_score as number).toFixed(2))}
                      </span>
                    ) : null}
                    {dt.user_comment ? (
                      <span style={{ marginLeft: "12px" }}>
                        Comment: {String(dt.user_comment)}
                      </span>
                    ) : null}
                  </div>
                </div>
              );
            })}
          </div>
        </div>
      ) : null}
    </PageShell>
  );
}
