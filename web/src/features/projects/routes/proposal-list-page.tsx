import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import { Link, useParams } from "react-router-dom";

import {
  approveProposal,
  getProject,
  listProposals,
  rejectProposal,
} from "@/shared/api/project-api";
import { projectQueryKeys } from "@/shared/api/project-query-keys";
import type {
  AutonomyLevel,
  Impact,
  Proposal,
  ProposalCategory,
  ProposalKind,
  ProposalOrigin,
  ProposalStatus,
} from "@/shared/types/project-types";
import { PageShell } from "@/shared/ui/components/page-shell";
import { usePageTitle } from "@/shared/ui/hooks/use-page-title";
import {
  OPPORTUNITY_CATEGORY_LABELS,
  OPPORTUNITY_CATEGORY_OPTIONS,
  OPPORTUNITY_EFFORT_LABELS,
  OPPORTUNITY_IMPACT_BG_COLORS,
  OPPORTUNITY_IMPACT_COLORS,
  OPPORTUNITY_KIND_LABELS,
  OPPORTUNITY_KIND_OPTIONS,
  OPPORTUNITY_ORIGIN_LABELS,
  OPPORTUNITY_ORIGIN_OPTIONS,
  buildProposalReviewSummary,
  formatPercent,
  getProposalCategory,
  getProposalConfidence,
  getProposalEffort,
  getProposalKind,
  getProposalOrigin,
  getProposalRisk,
  getProposalTaskCount,
} from "../model/opportunity-metadata";

const IMPACT_ORDER: Record<Impact, number> = {
  critical: 0,
  high: 1,
  medium: 2,
  low: 3,
};

const AUTONOMY_POLICY_LABELS: Record<AutonomyLevel, string> = {
  0: "Manual - 모든 제안 수동 승인 필요",
  1: "Low-impact 제안 자동 승인",
  2: "Low+Medium-impact 제안 자동 승인",
  3: "Low+Medium+High-impact 제안 자동 승인",
  4: "Full Auto - 모든 제안 자동 승인",
};

const STATUS_LABELS: Record<ProposalStatus, string> = {
  pending: "Pending",
  approved: "Approved",
  rejected: "Rejected",
  in_progress: "In Progress",
  completed: "Completed",
  failed: "Failed",
};

type ProposalSortOption = "impact" | "confidence" | "risk" | "recent";

interface PendingProposalCardProps {
  projectId: string;
  proposal: Proposal;
}

interface ResolvedProposalRowProps {
  projectId: string;
  proposal: Proposal;
}

function invalidateProposalViews(queryClient: ReturnType<typeof useQueryClient>, projectId: string) {
  void queryClient.invalidateQueries({
    queryKey: projectQueryKeys.proposals.all(projectId),
  });
  void queryClient.invalidateQueries({
    queryKey: projectQueryKeys.dashboard.summary(projectId),
  });
  void queryClient.invalidateQueries({
    queryKey: projectQueryKeys.opportunities.all(projectId),
  });
  void queryClient.invalidateQueries({
    queryKey: projectQueryKeys.opportunities.signals(projectId),
  });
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

function SignalPill({ label, color }: { label: string; color: string }) {
  return (
    <span
      style={{
        display: "inline-flex",
        alignItems: "center",
        gap: "6px",
        padding: "2px 8px",
        borderRadius: "999px",
        fontSize: "0.6875rem",
        background: "rgba(255,255,255,0.05)",
        color: "#cbd5e1",
      }}
    >
      <span
        style={{
          width: "7px",
          height: "7px",
          borderRadius: "999px",
          background: color,
        }}
      />
      {label}
    </span>
  );
}

function RiskScoreBadge({ score }: { score: number }) {
  const color = score < 0.3 ? "#4caf50" : score <= 0.6 ? "#f9a825" : "#d32f2f";
  const bgColor = score < 0.3 ? "#e8f5e9" : score <= 0.6 ? "#fffde7" : "#ffebee";
  return (
    <span
      style={{
        fontSize: "0.6875rem",
        fontWeight: 600,
        padding: "1px 6px",
        borderRadius: "4px",
        backgroundColor: bgColor,
        color,
      }}
    >
      Risk {score.toFixed(2)}
    </span>
  );
}

function isAutoApproved(proposal: Proposal): boolean {
  if (proposal.status !== "approved" && proposal.status !== "completed") {
    return false;
  }
  return !proposal.user_comment || proposal.user_comment.toLowerCase().includes("auto");
}

function compareProposals(
  left: Proposal,
  right: Proposal,
  sortBy: ProposalSortOption,
): number {
  if (sortBy === "confidence") {
    return getProposalConfidence(right) - getProposalConfidence(left);
  }
  if (sortBy === "risk") {
    return getProposalRisk(left) - getProposalRisk(right);
  }
  if (sortBy === "recent") {
    return new Date(right.created_at).getTime() - new Date(left.created_at).getTime();
  }

  return IMPACT_ORDER[left.estimated_impact] - IMPACT_ORDER[right.estimated_impact];
}

function matchesFilters(
  proposal: Proposal,
  impactFilter: Impact | "all",
  kindFilter: ProposalKind | "all",
  categoryFilter: ProposalCategory | "all",
  originFilter: ProposalOrigin | "all",
): boolean {
  return (
    (impactFilter === "all" || proposal.estimated_impact === impactFilter) &&
    (kindFilter === "all" || getProposalKind(proposal) === kindFilter) &&
    (categoryFilter === "all" || getProposalCategory(proposal) === categoryFilter) &&
    (originFilter === "all" || getProposalOrigin(proposal) === originFilter)
  );
}

function PendingProposalCard({ projectId, proposal }: PendingProposalCardProps) {
  const queryClient = useQueryClient();
  const [comment, setComment] = useState("");

  const approveMutation = useMutation({
    mutationFn: () =>
      approveProposal(projectId, proposal.id, {
        comment: comment.trim() || undefined,
      }),
    onSuccess: () => invalidateProposalViews(queryClient, projectId),
  });

  const rejectMutation = useMutation({
    mutationFn: () => rejectProposal(projectId, proposal.id),
    onSuccess: () => invalidateProposalViews(queryClient, projectId),
  });

  const isPending = approveMutation.isPending || rejectMutation.isPending;
  const signals = proposal.source_signals ?? [];

  return (
    <article
      className="section-card"
      style={{
        border: "1px solid var(--md-sys-color-outline-variant, #ccc)",
        borderRadius: "12px",
        padding: "16px",
        display: "grid",
        gap: "12px",
      }}
    >
      <div style={{ display: "flex", justifyContent: "space-between", gap: "12px", alignItems: "flex-start" }}>
        <div style={{ display: "grid", gap: "8px" }}>
          <div style={{ display: "flex", gap: "8px", flexWrap: "wrap", alignItems: "center" }}>
            <span
              style={{
                fontSize: "0.75rem",
                fontWeight: 600,
                padding: "2px 8px",
                borderRadius: "4px",
                color: OPPORTUNITY_IMPACT_COLORS[proposal.estimated_impact],
                backgroundColor: OPPORTUNITY_IMPACT_BG_COLORS[proposal.estimated_impact],
                textTransform: "uppercase",
              }}
            >
              {proposal.estimated_impact}
            </span>
            <MetaPill label={OPPORTUNITY_KIND_LABELS[getProposalKind(proposal)]} />
            <MetaPill label={OPPORTUNITY_CATEGORY_LABELS[getProposalCategory(proposal)]} />
            <MetaPill label={OPPORTUNITY_EFFORT_LABELS[getProposalEffort(proposal)]} />
            <MetaPill label={OPPORTUNITY_ORIGIN_LABELS[getProposalOrigin(proposal)]} />
            {proposal.cli_enriched ? <MetaPill label="CLI Enriched" tone="accent" /> : null}
            {proposal.requires_user_review ? <MetaPill label="Review Required" tone="warning" /> : null}
          </div>
          <h4 style={{ margin: 0 }}>{proposal.title}</h4>
        </div>
        <Link
          to={`/projects/${encodeURIComponent(projectId)}/proposals/${encodeURIComponent(proposal.id)}`}
          className="button secondary small"
          style={{ textDecoration: "none" }}
        >
          Details
        </Link>
      </div>

      <p
        style={{
          margin: 0,
          fontSize: "0.875rem",
          color: "var(--md-sys-color-on-surface, #333)",
          lineHeight: 1.6,
        }}
      >
        {proposal.description}
      </p>

      <div
        style={{
          display: "flex",
          gap: "10px",
          flexWrap: "wrap",
          fontSize: "0.8125rem",
          color: "var(--md-sys-color-on-surface-variant, #666)",
        }}
      >
        <span>Confidence {formatPercent(getProposalConfidence(proposal))}</span>
        <span>Risk {formatPercent(getProposalRisk(proposal))}</span>
        <span>Suggested Tasks {String(getProposalTaskCount(proposal))}</span>
      </div>

      {proposal.execution_plan_summary ? (
        <div
          style={{
            padding: "10px 12px",
            borderRadius: "8px",
            background: "rgba(255,255,255,0.04)",
            fontSize: "0.8125rem",
            color: "var(--md-sys-color-on-surface-variant, #64748b)",
          }}
        >
          <strong style={{ color: "var(--md-sys-color-on-surface, #e2e8f0)" }}>Execution Plan</strong>
          <div style={{ marginTop: "4px" }}>{proposal.execution_plan_summary}</div>
        </div>
      ) : null}

      {signals.length > 0 ? (
        <div style={{ display: "flex", gap: "6px", flexWrap: "wrap" }}>
          {signals.slice(0, 4).map((signal) => (
            <SignalPill
              key={`${proposal.id}-${signal.signal_type}-${signal.summary}`}
              label={signal.signal_type}
              color={OPPORTUNITY_IMPACT_COLORS[signal.severity]}
            />
          ))}
        </div>
      ) : null}

      <div style={{ fontSize: "0.8125rem", color: "var(--md-sys-color-on-surface-variant, #666)" }}>
        <strong>Reason:</strong> {proposal.reason}
      </div>

      <div style={{ fontSize: "0.75rem", color: "var(--md-sys-color-on-surface-variant, #999)" }}>
        <span>
          Source: {proposal.source_department_id} / {proposal.source_agent_id}
        </span>
        {proposal.target_department_ids.length > 0 ? (
          <span style={{ marginLeft: "16px" }}>
            Targets: {proposal.target_department_ids.join(", ")}
          </span>
        ) : null}
      </div>

      <div style={{ display: "flex", gap: "8px", alignItems: "center", flexWrap: "wrap" }}>
        <input
          placeholder="Comment (optional)"
          value={comment}
          onChange={(event) => setComment(event.target.value)}
          style={{
            flex: 1,
            minWidth: "220px",
            padding: "6px 10px",
            borderRadius: "6px",
            border: "1px solid var(--md-sys-color-outline-variant, #ccc)",
          }}
        />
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
          className="button secondary"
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

      {approveMutation.isError ? (
        <p style={{ color: "var(--md-sys-color-error, red)", margin: 0 }}>
          Failed to approve:{" "}
          {approveMutation.error instanceof Error
            ? approveMutation.error.message
            : "Unknown error"}
        </p>
      ) : null}
      {rejectMutation.isError ? (
        <p style={{ color: "var(--md-sys-color-error, red)", margin: 0 }}>
          Failed to reject:{" "}
          {rejectMutation.error instanceof Error
            ? rejectMutation.error.message
            : "Unknown error"}
        </p>
      ) : null}
    </article>
  );
}

function ResolvedProposalRow({ projectId, proposal }: ResolvedProposalRowProps) {
  const statusColor =
    proposal.status === "approved" || proposal.status === "completed"
      ? "#4caf50"
      : proposal.status === "rejected" || proposal.status === "failed"
        ? "#f44336"
        : "#2196f3";

  return (
    <Link
      to={`/projects/${encodeURIComponent(projectId)}/proposals/${encodeURIComponent(proposal.id)}`}
      style={{ textDecoration: "none", color: "inherit" }}
    >
      <div
        style={{
          display: "flex",
          alignItems: "flex-start",
          gap: "12px",
          padding: "14px 12px",
          borderBottom: "1px solid var(--md-sys-color-outline-variant, #eee)",
        }}
      >
        <div style={{ display: "grid", gap: "6px", flexShrink: 0 }}>
          <span
            style={{
              fontSize: "0.75rem",
              padding: "2px 8px",
              borderRadius: "4px",
              color: "#fff",
              backgroundColor: statusColor,
            }}
          >
            {STATUS_LABELS[proposal.status]}
          </span>
          <span
            style={{
              fontSize: "0.75rem",
              fontWeight: 600,
              padding: "2px 8px",
              borderRadius: "4px",
              color: OPPORTUNITY_IMPACT_COLORS[proposal.estimated_impact],
              backgroundColor: OPPORTUNITY_IMPACT_BG_COLORS[proposal.estimated_impact],
              textTransform: "uppercase",
            }}
          >
            {proposal.estimated_impact}
          </span>
        </div>

        <div style={{ flex: 1, minWidth: 0, display: "grid", gap: "6px" }}>
          <div style={{ display: "flex", gap: "8px", alignItems: "center", flexWrap: "wrap" }}>
            <strong>{proposal.title}</strong>
            <MetaPill label={OPPORTUNITY_KIND_LABELS[getProposalKind(proposal)]} />
            <MetaPill label={OPPORTUNITY_CATEGORY_LABELS[getProposalCategory(proposal)]} />
            <MetaPill label={OPPORTUNITY_ORIGIN_LABELS[getProposalOrigin(proposal)]} />
            {proposal.cli_enriched ? <MetaPill label="CLI Enriched" tone="accent" /> : null}
            {isAutoApproved(proposal) ? <MetaPill label="Auto" tone="accent" /> : null}
            <RiskScoreBadge score={getProposalRisk(proposal)} />
          </div>

          <div style={{ fontSize: "0.8125rem", color: "var(--md-sys-color-on-surface-variant, #666)" }}>
            {buildProposalReviewSummary(proposal)}
          </div>

          {proposal.user_comment ? (
            <p
              style={{
                margin: 0,
                fontSize: "0.8125rem",
                color: "var(--md-sys-color-on-surface-variant, #666)",
              }}
            >
              Comment: {proposal.user_comment}
            </p>
          ) : null}
        </div>

        <span
          style={{
            fontSize: "0.75rem",
            color: "var(--md-sys-color-on-surface-variant, #999)",
            flexShrink: 0,
          }}
        >
          {proposal.reviewed_at
            ? new Date(proposal.reviewed_at).toLocaleDateString()
            : ""}
        </span>
      </div>
    </Link>
  );
}

export function ProposalListPage() {
  const { projectId } = useParams<{ projectId: string }>();
  const safeProjectId = projectId ?? "";
  const queryClient = useQueryClient();

  usePageTitle("Proposals");

  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set());
  const [impactFilter, setImpactFilter] = useState<Impact | "all">("all");
  const [kindFilter, setKindFilter] = useState<ProposalKind | "all">("all");
  const [categoryFilter, setCategoryFilter] = useState<ProposalCategory | "all">("all");
  const [originFilter, setOriginFilter] = useState<ProposalOrigin | "all">("all");
  const [sortBy, setSortBy] = useState<ProposalSortOption>("impact");
  const [batchLoading, setBatchLoading] = useState(false);

  const projectQuery = useQuery({
    queryKey: projectQueryKeys.projects.detail(safeProjectId),
    queryFn: () => getProject(safeProjectId),
    enabled: safeProjectId.length > 0,
  });

  const proposalsQuery = useQuery({
    queryKey: projectQueryKeys.proposals.all(safeProjectId),
    queryFn: () => listProposals(safeProjectId),
    enabled: safeProjectId.length > 0,
  });

  if (!safeProjectId) {
    return (
      <PageShell title="Proposals">
        <p>Invalid project ID.</p>
      </PageShell>
    );
  }

  if (proposalsQuery.isPending) {
    return (
      <PageShell title="Proposals">
        <p>Loading proposals...</p>
      </PageShell>
    );
  }

  if (proposalsQuery.isError) {
    return (
      <PageShell title="Proposals">
        <p style={{ color: "var(--md-sys-color-error, red)" }}>
          Failed to load proposals.
        </p>
      </PageShell>
    );
  }

  const allProposals = proposalsQuery.data;
  const filteredProposals = allProposals.filter((proposal) =>
    matchesFilters(proposal, impactFilter, kindFilter, categoryFilter, originFilter),
  );

  const pending = filteredProposals
    .filter((proposal) => proposal.status === "pending")
    .sort((left, right) => compareProposals(left, right, sortBy));
  const resolved = filteredProposals
    .filter((proposal) => proposal.status !== "pending")
    .sort((left, right) => compareProposals(left, right, sortBy === "impact" ? "recent" : sortBy));

  const pendingIdSet = new Set(pending.map((proposal) => proposal.id));
  const selectedVisibleIds = Array.from(selectedIds).filter((id) => pendingIdSet.has(id));

  function toggleSelect(id: string) {
    setSelectedIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) {
        next.delete(id);
      } else {
        next.add(id);
      }
      return next;
    });
  }

  function selectAll() {
    setSelectedIds(new Set(pending.map((proposal) => proposal.id)));
  }

  function deselectAll() {
    setSelectedIds(new Set());
  }

  async function batchApprove() {
    if (selectedVisibleIds.length === 0) {
      return;
    }

    setBatchLoading(true);
    try {
      await Promise.all(
        selectedVisibleIds.map((id) => approveProposal(safeProjectId, id, {})),
      );
      setSelectedIds(new Set());
      invalidateProposalViews(queryClient, safeProjectId);
    } finally {
      setBatchLoading(false);
    }
  }

  async function batchReject() {
    if (selectedVisibleIds.length === 0) {
      return;
    }

    setBatchLoading(true);
    try {
      await Promise.all(selectedVisibleIds.map((id) => rejectProposal(safeProjectId, id)));
      setSelectedIds(new Set());
      invalidateProposalViews(queryClient, safeProjectId);
    } finally {
      setBatchLoading(false);
    }
  }

  return (
    <PageShell
      title="Proposals"
      description={`${String(pending.length)} pending, ${String(resolved.length)} resolved`}
      actions={
        <Link
          to={`/projects/${encodeURIComponent(safeProjectId)}`}
          className="button secondary"
          style={{ textDecoration: "none" }}
        >
          Back to Project
        </Link>
      }
    >
      {projectQuery.data?.settings ? (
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
          Approval Policy:{" "}
          {
            AUTONOMY_POLICY_LABELS[
              (projectQuery.data.settings.autonomy_level ?? 0) as AutonomyLevel
            ]
          }
        </div>
      ) : null}

      <section className="section-card" style={{ marginBottom: "16px" }}>
        <div
          style={{
            display: "flex",
            alignItems: "center",
            gap: "12px",
            flexWrap: "wrap",
            marginBottom: "12px",
          }}
        >
          <strong>Filters</strong>
          <select
            value={impactFilter}
            onChange={(event) => setImpactFilter(event.target.value as Impact | "all")}
          >
            <option value="all">All Impact</option>
            <option value="critical">Critical</option>
            <option value="high">High</option>
            <option value="medium">Medium</option>
            <option value="low">Low</option>
          </select>
          <select
            value={kindFilter}
            onChange={(event) => setKindFilter(event.target.value as ProposalKind | "all")}
          >
            <option value="all">All Kind</option>
            {OPPORTUNITY_KIND_OPTIONS.map((kind) => (
              <option key={kind} value={kind}>
                {OPPORTUNITY_KIND_LABELS[kind]}
              </option>
            ))}
          </select>
          <select
            value={categoryFilter}
            onChange={(event) =>
              setCategoryFilter(event.target.value as ProposalCategory | "all")
            }
          >
            <option value="all">All Category</option>
            {OPPORTUNITY_CATEGORY_OPTIONS.map((category) => (
              <option key={category} value={category}>
                {OPPORTUNITY_CATEGORY_LABELS[category]}
              </option>
            ))}
          </select>
          <select
            value={originFilter}
            onChange={(event) =>
              setOriginFilter(event.target.value as ProposalOrigin | "all")
            }
          >
            <option value="all">All Origin</option>
            {OPPORTUNITY_ORIGIN_OPTIONS.map((origin) => (
              <option key={origin} value={origin}>
                {OPPORTUNITY_ORIGIN_LABELS[origin]}
              </option>
            ))}
          </select>
          <select
            value={sortBy}
            onChange={(event) => setSortBy(event.target.value as ProposalSortOption)}
          >
            <option value="impact">Sort: Impact</option>
            <option value="confidence">Sort: Confidence</option>
            <option value="risk">Sort: Risk</option>
            <option value="recent">Sort: Recent</option>
          </select>
        </div>
        <div style={{ fontSize: "0.8125rem", color: "var(--md-sys-color-on-surface-variant, #666)" }}>
          Showing {String(filteredProposals.length)} of {String(allProposals.length)} proposals.
        </div>
      </section>

      <section>
        <div style={{ display: "flex", alignItems: "center", gap: "12px", marginBottom: "12px", flexWrap: "wrap" }}>
          <h3 style={{ margin: 0 }}>Pending ({String(pending.length)})</h3>

          {pending.length > 0 ? (
            <>
              <button
                type="button"
                className="button secondary small"
                onClick={selectedVisibleIds.length === pending.length ? deselectAll : selectAll}
              >
                {selectedVisibleIds.length === pending.length ? "Deselect All" : "Select All"}
              </button>

              {selectedVisibleIds.length > 0 ? (
                <>
                  <button
                    type="button"
                    className="button small"
                    onClick={() => void batchApprove()}
                    disabled={batchLoading}
                    style={{ backgroundColor: "#4caf50", color: "#fff", border: "none" }}
                  >
                    {batchLoading
                      ? "Processing..."
                      : `Approve Selected (${String(selectedVisibleIds.length)})`}
                  </button>
                  <button
                    type="button"
                    className="button small"
                    onClick={() => void batchReject()}
                    disabled={batchLoading}
                    style={{ backgroundColor: "#f44336", color: "#fff", border: "none" }}
                  >
                    Reject Selected ({String(selectedVisibleIds.length)})
                  </button>
                </>
              ) : null}
            </>
          ) : null}
        </div>

        {pending.length === 0 ? (
          <div className="section-card" style={{ textAlign: "center", padding: "20px" }}>
            <p style={{ color: "var(--md-sys-color-on-surface-variant, #999)" }}>
              No pending proposals.
            </p>
          </div>
        ) : null}

        {pending.map((proposal) => (
          <div key={proposal.id} style={{ display: "flex", alignItems: "flex-start", gap: "8px", marginBottom: "12px" }}>
            <input
              type="checkbox"
              checked={selectedIds.has(proposal.id)}
              onChange={() => toggleSelect(proposal.id)}
              style={{ marginTop: "20px", flexShrink: 0 }}
            />
            <div style={{ flex: 1 }}>
              <PendingProposalCard projectId={safeProjectId} proposal={proposal} />
            </div>
          </div>
        ))}
      </section>

      {resolved.length > 0 ? (
        <section className="section-card" style={{ marginTop: "16px" }}>
          <h3 style={{ marginTop: 0 }}>Recent ({String(resolved.length)})</h3>
          {resolved.map((proposal) => (
            <ResolvedProposalRow
              key={proposal.id}
              projectId={safeProjectId}
              proposal={proposal}
            />
          ))}
        </section>
      ) : null}
    </PageShell>
  );
}
