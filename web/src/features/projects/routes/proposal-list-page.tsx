import { useQuery, useMutation, useQueryClient } from "@tanstack/react-query";
import { useParams, Link } from "react-router-dom";
import { useState } from "react";

import {
  listProposals,
  approveProposal,
  rejectProposal,
  getProject,
} from "@/shared/api/project-api";
import { projectQueryKeys } from "@/shared/api/project-query-keys";
import type { AutonomyLevel, Impact, Proposal, ProposalStatus } from "@/shared/types/project-types";
import { PageShell } from "@/shared/ui/components/page-shell";
import { usePageTitle } from "@/shared/ui/hooks/use-page-title";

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

const AUTONOMY_POLICY_LABELS: Record<AutonomyLevel, string> = {
  0: "Manual \u2014 \uBAA8\uB4E0 \uC81C\uC548 \uC218\uB3D9 \uC2B9\uC778 \uD544\uC694",
  1: "Low-impact \uC81C\uC548 \uC790\uB3D9 \uC2B9\uC778",
  2: "Low+Medium-impact \uC81C\uC548 \uC790\uB3D9 \uC2B9\uC778",
  3: "Low+Medium+High-impact \uC81C\uC548 \uC790\uB3D9 \uC2B9\uC778",
  4: "Full Auto \u2014 \uBAA8\uB4E0 \uC81C\uC548 \uC790\uB3D9 \uC2B9\uC778",
};

const STATUS_LABELS: Record<ProposalStatus, string> = {
  pending: "Pending",
  approved: "Approved",
  rejected: "Rejected",
  in_progress: "In Progress",
  completed: "Completed",
  failed: "Failed",
};

interface PendingProposalCardProps {
  projectId: string;
  proposal: Proposal;
}

function PendingProposalCard({ projectId, proposal }: PendingProposalCardProps) {
  const queryClient = useQueryClient();
  const [comment, setComment] = useState("");

  const approveMutation = useMutation({
    mutationFn: () =>
      approveProposal(projectId, proposal.id, {
        comment: comment.trim() || undefined,
      }),
    onSuccess: () => {
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.proposals.all(projectId),
      });
    },
  });

  const rejectMutation = useMutation({
    mutationFn: () => rejectProposal(projectId, proposal.id),
    onSuccess: () => {
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.proposals.all(projectId),
      });
    },
  });

  const isPending = approveMutation.isPending || rejectMutation.isPending;

  return (
    <div
      className="section-card"
      style={{
        border: "1px solid var(--md-sys-color-outline-variant, #ccc)",
        borderRadius: "12px",
        padding: "16px",
        marginBottom: "12px",
      }}
    >
      <div
        style={{
          display: "flex",
          alignItems: "center",
          gap: "12px",
          marginBottom: "12px",
        }}
      >
        <span
          style={{
            fontSize: "0.75rem",
            fontWeight: 600,
            padding: "2px 8px",
            borderRadius: "4px",
            color: IMPACT_COLORS[proposal.estimated_impact],
            backgroundColor: IMPACT_BG_COLORS[proposal.estimated_impact],
            textTransform: "uppercase",
          }}
        >
          {proposal.estimated_impact}
        </span>
        <h4 style={{ margin: 0, flex: 1 }}>{proposal.title}</h4>
      </div>

      <p
        style={{
          margin: "0 0 8px 0",
          fontSize: "0.875rem",
          color: "var(--md-sys-color-on-surface, #333)",
        }}
      >
        {proposal.description}
      </p>

      <p
        style={{
          margin: "0 0 12px 0",
          fontSize: "0.8125rem",
          color: "var(--md-sys-color-on-surface-variant, #666)",
        }}
      >
        Reason: {proposal.reason}
      </p>

      <div
        style={{
          fontSize: "0.75rem",
          color: "var(--md-sys-color-on-surface-variant, #999)",
          marginBottom: "12px",
        }}
      >
        <span>
          Source: {proposal.source_department_id} / {proposal.source_agent_id}
        </span>
        {proposal.target_department_ids.length > 0 ? (
          <span style={{ marginLeft: "16px" }}>
            Targets: {proposal.target_department_ids.join(", ")}
          </span>
        ) : null}
      </div>

      <div
        style={{
          display: "flex",
          gap: "8px",
          alignItems: "center",
          flexWrap: "wrap",
        }}
      >
        <input
          placeholder="Comment (optional)"
          value={comment}
          onChange={(event) => setComment(event.target.value)}
          style={{
            flex: 1,
            minWidth: "200px",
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
        <p style={{ color: "var(--md-sys-color-error, red)", marginTop: "8px" }}>
          Failed to approve:{" "}
          {approveMutation.error instanceof Error
            ? approveMutation.error.message
            : "Unknown error"}
        </p>
      ) : null}
      {rejectMutation.isError ? (
        <p style={{ color: "var(--md-sys-color-error, red)", marginTop: "8px" }}>
          Failed to reject:{" "}
          {rejectMutation.error instanceof Error
            ? rejectMutation.error.message
            : "Unknown error"}
        </p>
      ) : null}
    </div>
  );
}

interface ResolvedProposalRowProps {
  proposal: Proposal;
}

function ResolvedProposalRow({ proposal }: ResolvedProposalRowProps) {
  const statusColor =
    proposal.status === "approved" || proposal.status === "completed"
      ? "#4caf50"
      : proposal.status === "rejected" || proposal.status === "failed"
        ? "#f44336"
        : "#2196f3";

  return (
    <div
      style={{
        display: "flex",
        alignItems: "center",
        gap: "12px",
        padding: "12px",
        borderBottom: "1px solid var(--md-sys-color-outline-variant, #eee)",
      }}
    >
      <span
        style={{
          fontSize: "0.75rem",
          padding: "2px 8px",
          borderRadius: "4px",
          color: "#fff",
          backgroundColor: statusColor,
          flexShrink: 0,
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
          color: IMPACT_COLORS[proposal.estimated_impact],
          backgroundColor: IMPACT_BG_COLORS[proposal.estimated_impact],
          flexShrink: 0,
        }}
      >
        {proposal.estimated_impact}
      </span>
      <div style={{ flex: 1, minWidth: 0 }}>
        <strong>
          {proposal.title}
          {proposal.user_comment?.startsWith("Auto-approved") ? (
            <span
              style={{
                marginLeft: "8px",
                fontSize: "0.6875rem",
                fontWeight: 600,
                padding: "1px 6px",
                borderRadius: "4px",
                backgroundColor: "#e3f2fd",
                color: "#1565c0",
              }}
            >
              Auto
            </span>
          ) : null}
        </strong>
        {proposal.user_comment ? (
          <p
            style={{
              margin: "4px 0 0 0",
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
  );
}

export function ProposalListPage() {
  const { projectId } = useParams<{ projectId: string }>();
  const safeProjectId = projectId ?? "";

  usePageTitle("Proposals");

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
  const pending = allProposals.filter((p) => p.status === "pending");
  const resolved = allProposals.filter((p) => p.status !== "pending");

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
      {/* Autonomy Policy */}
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
          Approval Policy: {AUTONOMY_POLICY_LABELS[(projectQuery.data.settings.autonomy_level ?? 0) as AutonomyLevel]}
        </div>
      ) : null}

      {/* Pending Proposals */}
      <section>
        <h3>Pending ({String(pending.length)})</h3>
        {pending.length === 0 ? (
          <div
            className="section-card"
            style={{ textAlign: "center", padding: "20px" }}
          >
            <p
              style={{
                color: "var(--md-sys-color-on-surface-variant, #999)",
              }}
            >
              No pending proposals.
            </p>
          </div>
        ) : null}
        {pending.map((proposal) => (
          <PendingProposalCard
            key={proposal.id}
            projectId={safeProjectId}
            proposal={proposal}
          />
        ))}
      </section>

      {/* Resolved Proposals */}
      {resolved.length > 0 ? (
        <section className="section-card" style={{ marginTop: "16px" }}>
          <h3 style={{ marginTop: 0 }}>
            Recent ({String(resolved.length)})
          </h3>
          {resolved.map((proposal) => (
            <ResolvedProposalRow key={proposal.id} proposal={proposal} />
          ))}
        </section>
      ) : null}
    </PageShell>
  );
}
