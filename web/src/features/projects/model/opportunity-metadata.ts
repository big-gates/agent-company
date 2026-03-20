import type {
  EstimatedEffort,
  Impact,
  OpportunitySignal,
  Proposal,
  ProposalCategory,
  ProposalKind,
  ProposalOrigin,
} from "@/shared/types/project-types";

export const OPPORTUNITY_KIND_LABELS: Record<ProposalKind, string> = {
  task: "Task",
  epic: "Epic",
};

export const OPPORTUNITY_CATEGORY_LABELS: Record<ProposalCategory, string> = {
  general: "General",
  bugfix: "Bugfix",
  test_gap: "Test Gap",
  refactor: "Refactor",
  docs: "Docs",
  dependency: "Dependency",
  performance: "Performance",
  reliability: "Reliability",
  cross_dept_follow_up: "Cross-Dept",
  product_improvement: "Product",
  ops_optimization: "Ops",
};

export const OPPORTUNITY_ORIGIN_LABELS: Record<ProposalOrigin, string> = {
  manual: "Manual",
  patrol: "Patrol",
  task_failure: "Task Failure",
  task_completion: "Task Completion",
  shared_context: "Shared Context",
  runtime_monitoring: "Runtime Monitoring",
  learning_insight: "Learning Insight",
  user_exploration: "User Exploration",
};

export const OPPORTUNITY_EFFORT_LABELS: Record<EstimatedEffort, string> = {
  small: "Small",
  medium: "Medium",
  large: "Large",
};

export const OPPORTUNITY_IMPACT_COLORS: Record<Impact, string> = {
  low: "#4caf50",
  medium: "#2196f3",
  high: "#ff9800",
  critical: "#f44336",
};

export const OPPORTUNITY_IMPACT_BG_COLORS: Record<Impact, string> = {
  low: "#e8f5e9",
  medium: "#e3f2fd",
  high: "#fff3e0",
  critical: "#ffebee",
};

export const OPPORTUNITY_KIND_OPTIONS: ProposalKind[] = ["task", "epic"];

export const OPPORTUNITY_CATEGORY_OPTIONS: ProposalCategory[] = [
  "general",
  "bugfix",
  "test_gap",
  "refactor",
  "docs",
  "dependency",
  "performance",
  "reliability",
  "cross_dept_follow_up",
  "product_improvement",
  "ops_optimization",
];

export const OPPORTUNITY_ORIGIN_OPTIONS: ProposalOrigin[] = [
  "manual",
  "patrol",
  "task_failure",
  "task_completion",
  "shared_context",
  "runtime_monitoring",
  "learning_insight",
  "user_exploration",
];

export function getProposalKind(proposal: Proposal): ProposalKind {
  return proposal.proposal_kind ?? "task";
}

export function getProposalCategory(proposal: Proposal): ProposalCategory {
  return proposal.category ?? "general";
}

export function getProposalOrigin(proposal: Proposal): ProposalOrigin {
  return proposal.origin ?? "manual";
}

export function getProposalEffort(proposal: Proposal): EstimatedEffort {
  return proposal.estimated_effort ?? "small";
}

export function getProposalConfidence(proposal: Proposal): number {
  return proposal.confidence_score ?? 0;
}

export function getProposalRisk(proposal: Proposal): number {
  return proposal.risk_score ?? 0;
}

export function getProposalTaskCount(proposal: Proposal): number {
  return proposal.suggested_task_count ?? 1;
}

export function formatPercent(value: number | undefined): string {
  return `${Math.round((value ?? 0) * 100)}%`;
}

export function formatSignalMetric(signal: OpportunitySignal): string | null {
  if (signal.metric_value === undefined || signal.metric_value === null) {
    return null;
  }

  if (signal.threshold === undefined || signal.threshold === null) {
    return `value ${signal.metric_value.toFixed(1)}`;
  }

  return `value ${signal.metric_value.toFixed(1)} / threshold ${signal.threshold.toFixed(1)}`;
}

export function buildProposalReviewSummary(proposal: Proposal): string {
  return [
    OPPORTUNITY_KIND_LABELS[getProposalKind(proposal)],
    OPPORTUNITY_CATEGORY_LABELS[getProposalCategory(proposal)],
    `Confidence ${formatPercent(getProposalConfidence(proposal))}`,
    `Risk ${formatPercent(getProposalRisk(proposal))}`,
  ].join(" · ");
}
