export type BlockedReasonCode =
  | "structured-fields-missing"
  | "lead-handoff-invalid"
  | "verification-command-missing"
  | "verification-target-files-empty"
  | "verification-rust-config-missing"
  | "verification-node-config-missing"
  | "verification-node-scripts-missing"
  | "verification-python-config-missing"
  | "work-source-missing"
  | "template-path-forbidden"
  | "git-state-unavailable"
  | "approval-user-final"
  | "approval-transition"
  | "approval-followup-directive"
  | "policy-reapproval"
  | "policy-context-unavailable"
  | "approval-matrix-unavailable"
  | "agent-routing-missing"
  | "cli-timeout"
  | "cli-cancelled"
  | "cli-nonzero"
  | "cli-provider-missing"
  | "cli-spawn-failed"
  | "generic";

export type BlockedGuide = {
  typeLabel: string;
  headline: string;
  businessCause: string;
  reasonSummary: string;
  actions: string[];
  directiveTemplate: string;
};
