import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "react-router-dom";

import {
  approveProposal,
  listOpportunities,
  listOpportunitySignals,
  rejectProposal,
  scanOpportunities,
} from "@/shared/api/project-api";
import { projectQueryKeys } from "@/shared/api/project-query-keys";
import {
  OPPORTUNITY_CATEGORY_LABELS,
  OPPORTUNITY_EFFORT_LABELS,
  OPPORTUNITY_IMPACT_COLORS,
  formatPercent,
  formatSignalMetric,
  getProposalCategory,
  getProposalConfidence,
  getProposalEffort,
  getProposalKind,
  getProposalRisk,
  getProposalTaskCount,
} from "../model/opportunity-metadata";
import type {
  DepartmentOverview,
  OpportunityScanConfig,
  OpportunityScanStatus,
  OpportunitySignal,
  Proposal,
} from "@/shared/types/project-types";

interface DevelopmentOpportunitiesPanelProps {
  projectId: string;
  departments: DepartmentOverview[];
  scanConfig?: OpportunityScanConfig;
  scanStatus?: OpportunityScanStatus;
}

function formatScanTimestamp(value?: string | null): string {
  if (!value) {
    return "not run yet";
  }

  const date = new Date(value);
  if (Number.isNaN(date.getTime())) {
    return "not run yet";
  }

  return date.toLocaleString();
}

function SignalPill({ signal }: { signal: OpportunitySignal }) {
  return (
    <span
      style={{
        display: "inline-flex",
        alignItems: "center",
        gap: "6px",
        padding: "2px 8px",
        borderRadius: "999px",
        fontSize: "11px",
        background: "rgba(255,255,255,0.05)",
        color: "#cbd5e1",
      }}
      title={signal.summary}
    >
      <span
        style={{
          width: "7px",
          height: "7px",
          borderRadius: "999px",
          background: OPPORTUNITY_IMPACT_COLORS[signal.severity],
        }}
      />
      {signal.signal_type}
    </span>
  );
}

function OpportunityCard({
  projectId,
  proposal,
  departmentMap,
  onApprove,
  onReject,
  isApproving,
  isRejecting,
}: {
  projectId: string;
  proposal: Proposal;
  departmentMap: Map<string, string>;
  onApprove: (proposalId: string) => void;
  onReject: (proposalId: string) => void;
  isApproving: boolean;
  isRejecting: boolean;
}) {
  const category = getProposalCategory(proposal);
  const effort = getProposalEffort(proposal);
  const confidence = getProposalConfidence(proposal);
  const risk = getProposalRisk(proposal);
  const targetNames = (proposal.target_department_ids ?? [])
    .map((id) => departmentMap.get(id) ?? id)
    .join(", ");

  return (
    <article
      className="section-card"
      style={{
        padding: "14px",
        display: "grid",
        gap: "10px",
      }}
    >
      <div style={{ display: "flex", justifyContent: "space-between", gap: "8px", alignItems: "flex-start" }}>
        <div>
          <div style={{ display: "flex", gap: "8px", alignItems: "center", flexWrap: "wrap" }}>
            <span
              style={{
                fontSize: "11px",
                fontWeight: 700,
                color: OPPORTUNITY_IMPACT_COLORS[proposal.estimated_impact],
                textTransform: "uppercase",
              }}
            >
              {proposal.estimated_impact}
            </span>
            <span style={{ fontSize: "11px", color: "#94a3b8" }}>
              {OPPORTUNITY_CATEGORY_LABELS[category]}
            </span>
            <span style={{ fontSize: "11px", color: "#94a3b8" }}>
              {OPPORTUNITY_EFFORT_LABELS[effort]}
            </span>
          </div>
          <h4 style={{ margin: "6px 0 0 0", fontSize: "0.95rem" }}>{proposal.title}</h4>
        </div>
        <Link
          to={`/projects/${encodeURIComponent(projectId)}/proposals/${encodeURIComponent(proposal.id)}`}
          style={{ fontSize: "12px", color: "#93c5fd", textDecoration: "none" }}
        >
          Details
        </Link>
      </div>

      <p style={{ margin: 0, fontSize: "13px", color: "#cbd5e1" }}>{proposal.description}</p>

      {proposal.execution_plan_summary ? (
        <div style={{ fontSize: "12px", color: "#94a3b8" }}>
          Plan: {proposal.execution_plan_summary}
        </div>
      ) : null}

      <div style={{ display: "flex", gap: "10px", flexWrap: "wrap", fontSize: "12px", color: "#94a3b8" }}>
        <span>Confidence {formatPercent(confidence)}</span>
        <span>Risk {Math.round(risk * 100)}%</span>
        <span>Tasks {String(getProposalTaskCount(proposal))}</span>
        {targetNames ? <span>Targets {targetNames}</span> : null}
      </div>

      <div style={{ display: "flex", gap: "6px", flexWrap: "wrap" }}>
        {(proposal.source_signals ?? []).slice(0, 3).map((signal) => (
          <SignalPill
            key={`${proposal.id}-${signal.signal_type}-${signal.summary}`}
            signal={signal}
          />
        ))}
      </div>

      {proposal.status === "pending" ? (
        <div style={{ display: "flex", gap: "8px", justifyContent: "flex-end", flexWrap: "wrap" }}>
          <button
            className="button secondary"
            type="button"
            onClick={() => onReject(proposal.id)}
            disabled={isApproving || isRejecting}
          >
            {isRejecting ? "Rejecting..." : "Reject"}
          </button>
          <button
            className="button"
            type="button"
            onClick={() => onApprove(proposal.id)}
            disabled={isApproving || isRejecting}
          >
            {isApproving ? "Approving..." : "Approve"}
          </button>
        </div>
      ) : null}
    </article>
  );
}

function SignalRow({
  signal,
  departmentMap,
}: {
  signal: OpportunitySignal;
  departmentMap: Map<string, string>;
}) {
  const deptLabel = signal.related_department_id
    ? departmentMap.get(signal.related_department_id) ?? signal.related_department_id
    : "Project";

  return (
    <div
      style={{
        display: "grid",
        gap: "4px",
        padding: "10px 0",
        borderBottom: "1px solid rgba(148, 163, 184, 0.08)",
      }}
    >
      <div style={{ display: "flex", gap: "8px", alignItems: "center", flexWrap: "wrap" }}>
        <span
          style={{
            fontSize: "11px",
            fontWeight: 700,
            color: OPPORTUNITY_IMPACT_COLORS[signal.severity],
            textTransform: "uppercase",
          }}
        >
          {signal.severity}
        </span>
        <span style={{ fontSize: "12px", color: "#e2e8f0" }}>{signal.summary}</span>
      </div>
      <div style={{ fontSize: "11px", color: "#94a3b8" }}>
        {deptLabel} · {OPPORTUNITY_CATEGORY_LABELS[signal.suggested_category]}
        {formatSignalMetric(signal) ? ` · ${formatSignalMetric(signal)}` : ""}
      </div>
    </div>
  );
}

export function DevelopmentOpportunitiesPanel({
  projectId,
  departments,
  scanConfig,
  scanStatus,
}: DevelopmentOpportunitiesPanelProps) {
  const queryClient = useQueryClient();
  const departmentMap = new Map(departments.map((dept) => [dept.id, dept.name]));
  const invalidateRelatedQueries = () => {
    void queryClient.invalidateQueries({
      queryKey: projectQueryKeys.opportunities.all(projectId),
    });
    void queryClient.invalidateQueries({
      queryKey: projectQueryKeys.opportunities.signals(projectId),
    });
    void queryClient.invalidateQueries({
      queryKey: projectQueryKeys.proposals.all(projectId),
    });
    void queryClient.invalidateQueries({
      queryKey: projectQueryKeys.dashboard.summary(projectId),
    });
  };

  const opportunitiesQuery = useQuery({
    queryKey: projectQueryKeys.opportunities.all(projectId),
    queryFn: () => listOpportunities(projectId),
    enabled: projectId.length > 0,
    staleTime: 15_000,
    refetchInterval: 20_000,
  });

  const signalsQuery = useQuery({
    queryKey: projectQueryKeys.opportunities.signals(projectId),
    queryFn: () => listOpportunitySignals(projectId),
    enabled: projectId.length > 0,
    staleTime: 15_000,
    refetchInterval: 30_000,
  });

  const scanMutation = useMutation({
    mutationFn: () => scanOpportunities(projectId),
    onSuccess: invalidateRelatedQueries,
  });

  const approveMutation = useMutation({
    mutationFn: (proposalId: string) => approveProposal(projectId, proposalId, {}),
    onSuccess: invalidateRelatedQueries,
  });

  const rejectMutation = useMutation({
    mutationFn: (proposalId: string) => rejectProposal(projectId, proposalId),
    onSuccess: invalidateRelatedQueries,
  });

  const opportunities = opportunitiesQuery.data ?? [];
  const immediateActions = opportunities.filter((proposal) => getProposalKind(proposal) === "task");
  const epics = opportunities.filter((proposal) => getProposalKind(proposal) === "epic");
  const signals = signalsQuery.data ?? [];

  return (
    <section className="section-card" style={{ marginBottom: "16px", padding: "16px" }}>
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          gap: "12px",
          alignItems: "center",
          flexWrap: "wrap",
          marginBottom: "14px",
        }}
      >
        <div>
          <h3 style={{ margin: 0 }}>Development Opportunities</h3>
          <div style={{ fontSize: "12px", color: "#94a3b8", marginTop: "4px" }}>
            Rule-based detection with optional CLI enrichment for proposal wording and epic shaping.
          </div>
          <div style={{ fontSize: "12px", color: "#64748b", marginTop: "6px" }}>
            Auto scan {scanConfig?.enabled === false ? "off" : "on"}
            {scanConfig?.interval_sec ? ` · every ${String(scanConfig.interval_sec)}s` : ""}
            {` · last scan ${formatScanTimestamp(scanStatus?.last_scanned_at)}`}
            {scanStatus?.last_scanned_at
              ? ` · ${String(scanStatus.last_scan_candidates)} candidates / ${String(scanStatus.last_scan_created)} proposals`
              : ""}
          </div>
        </div>
        <button
          className="button"
          type="button"
          onClick={() => scanMutation.mutate()}
          disabled={scanMutation.isPending}
        >
          {scanMutation.isPending ? "Scanning..." : "Scan now"}
        </button>
      </div>

      {scanMutation.data ? (
        <div
          style={{
            marginBottom: "14px",
            padding: "10px 12px",
            borderRadius: "8px",
            background: "rgba(76, 175, 80, 0.08)",
            color: "#c8e6c9",
            fontSize: "12px",
          }}
        >
          Detected {String(scanMutation.data.candidates_detected)} candidate(s), created {String(scanMutation.data.proposals_created)} new proposal(s).
        </div>
      ) : null}

      <div style={{ display: "grid", gap: "16px", gridTemplateColumns: "repeat(auto-fit, minmax(280px, 1fr))" }}>
        <div style={{ display: "grid", gap: "12px" }}>
          <h4 style={{ margin: 0, fontSize: "0.85rem", color: "#cbd5e1" }}>Immediate Actions</h4>
          {immediateActions.length === 0 ? (
            <div style={{ fontSize: "13px", color: "#94a3b8" }}>No immediate action proposals right now.</div>
          ) : (
            immediateActions.slice(0, 4).map((proposal) => (
              <OpportunityCard
                key={proposal.id}
                projectId={projectId}
                proposal={proposal}
                departmentMap={departmentMap}
                onApprove={(proposalId) => approveMutation.mutate(proposalId)}
                onReject={(proposalId) => rejectMutation.mutate(proposalId)}
                isApproving={
                  approveMutation.isPending &&
                  approveMutation.variables === proposal.id
                }
                isRejecting={
                  rejectMutation.isPending &&
                  rejectMutation.variables === proposal.id
                }
              />
            ))
          )}
        </div>

        <div style={{ display: "grid", gap: "12px" }}>
          <h4 style={{ margin: 0, fontSize: "0.85rem", color: "#cbd5e1" }}>Improvement Epics</h4>
          {epics.length === 0 ? (
            <div style={{ fontSize: "13px", color: "#94a3b8" }}>No cross-department epics are open.</div>
          ) : (
            epics.slice(0, 3).map((proposal) => (
              <OpportunityCard
                key={proposal.id}
                projectId={projectId}
                proposal={proposal}
                departmentMap={departmentMap}
                onApprove={(proposalId) => approveMutation.mutate(proposalId)}
                onReject={(proposalId) => rejectMutation.mutate(proposalId)}
                isApproving={
                  approveMutation.isPending &&
                  approveMutation.variables === proposal.id
                }
                isRejecting={
                  rejectMutation.isPending &&
                  rejectMutation.variables === proposal.id
                }
              />
            ))
          )}
        </div>
      </div>

      <div style={{ marginTop: "18px" }}>
        <h4 style={{ margin: "0 0 10px 0", fontSize: "0.85rem", color: "#cbd5e1" }}>Observed Signals</h4>
        {signalsQuery.isPending ? (
          <div style={{ fontSize: "13px", color: "#94a3b8" }}>Loading signals...</div>
        ) : signals.length === 0 ? (
          <div style={{ fontSize: "13px", color: "#94a3b8" }}>No active signals right now.</div>
        ) : (
          <div>
            {signals.slice(0, 8).map((signal, index) => (
              <SignalRow
                key={`${signal.signal_type}-${signal.summary}-${String(index)}`}
                signal={signal}
                departmentMap={departmentMap}
              />
            ))}
          </div>
        )}
      </div>
    </section>
  );
}
