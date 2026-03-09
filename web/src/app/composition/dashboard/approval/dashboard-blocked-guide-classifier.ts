import {
  type StageInboxItem,
  isApprovalGateBlockedItem,
  normalizeBlockedEventSource,
} from "@/app/composition/dashboard/stage/dashboard-stage-workflow-core";
import type { BlockedReasonCode } from "./dashboard-blocked-guide-types";

export function classifyBlockedReason(item: StageInboxItem): BlockedReasonCode {
  if (item.hasRequiredStructuredFields === false && isApprovalGateBlockedItem(item)) {
    return "structured-fields-missing";
  }

  const normalizedReason = (item.rawReason?.trim() || item.reason.trim()).toLowerCase();
  const normalizedSource = normalizeBlockedEventSource(item.source);
  if (
    normalizedSource === "directive-structured-fields" ||
    normalizedReason.includes("failurekind=directivefieldmissing")
  ) {
    return "structured-fields-missing";
  }
  if (normalizedReason.includes("failurekind=leadhandoffinvalid")) {
    return "lead-handoff-invalid";
  }
  if (normalizedReason.includes("failurekind=verificationcommandmissing")) {
    if (normalizedReason.includes("targetfilesempty")) {
      return "verification-target-files-empty";
    }
    if (normalizedReason.includes("rustcargotomlmissing")) {
      return "verification-rust-config-missing";
    }
    if (
      normalizedReason.includes("nodepackagejsonmissing") ||
      normalizedReason.includes("nodepackagejsonparseerror")
    ) {
      return "verification-node-config-missing";
    }
    if (normalizedReason.includes("nodescriptsmissing")) {
      return "verification-node-scripts-missing";
    }
    if (normalizedReason.includes("pythonconfigmissing")) {
      return "verification-python-config-missing";
    }
    return "verification-command-missing";
  }

  if (normalizedSource === "approval-gate-user") {
    return "approval-user-final";
  }
  if (normalizedSource === "approval-gate-followup") {
    return "approval-followup-directive";
  }
  if (normalizedSource === "approval-gate") {
    return "approval-transition";
  }
  if (normalizedSource === "policy-reapproval") {
    return "policy-reapproval";
  }
  if (normalizedSource === "policy-context") {
    return "policy-context-unavailable";
  }
  if (normalizedSource === "approval-matrix") {
    return "approval-matrix-unavailable";
  }
  if (normalizedSource === "agent-routing") {
    return "agent-routing-missing";
  }
  if (normalizedSource === "auto-cli") {
    if (normalizedReason.includes("실행 시간 초과") || normalizedReason.includes("timeout")) {
      return "cli-timeout";
    }
    if (normalizedReason.includes("실행 취소") || normalizedReason.includes("cancel")) {
      return "cli-cancelled";
    }
    if (
      normalizedReason.includes("non-zero exit") ||
      normalizedReason.includes("exit status") ||
      normalizedReason.includes("exit code")
    ) {
      return "cli-nonzero";
    }
    if (
      normalizedReason.includes("cli가 설치되어 있지 않습니다") ||
      normalizedReason.includes("cli not installed")
    ) {
      return "cli-provider-missing";
    }
    if (normalizedReason.includes("실행 실패") || normalizedReason.includes("spawn")) {
      return "cli-spawn-failed";
    }
  }

  if (
    normalizedReason.includes("policy context unavailable") ||
    normalizedReason.includes("policy context read error")
  ) {
    return "policy-context-unavailable";
  }
  if (
    normalizedReason.includes("approval matrix unavailable") ||
    normalizedReason.includes("approval rules read error")
  ) {
    return "approval-matrix-unavailable";
  }
  if (
    normalizedReason.includes("policy hash changed") ||
    normalizedReason.includes("must be re-approved")
  ) {
    return "policy-reapproval";
  }
  if (
    normalizedReason.includes("split backlog follow-up directive required") ||
    normalizedReason.includes("follow-up directive")
  ) {
    return "approval-followup-directive";
  }
  if (
    normalizedReason.includes("user final approval required") ||
    normalizedReason.includes("사용자 최종 승인")
  ) {
    return "approval-user-final";
  }
  if (
    normalizedReason.includes("approval required for transition") ||
    normalizedReason.includes("validate approval first")
  ) {
    return "approval-transition";
  }
  if (
    normalizedReason.includes("no registered agents found") ||
    normalizedReason.includes("에이전트가 없습니다")
  ) {
    return "agent-routing-missing";
  }
  if (
    normalizedReason.includes("유효한 work 소스 변경이 감지되지 않았습니다") ||
    normalizedReason.includes("work 소스 변경") ||
    normalizedReason.includes("work source change") ||
    normalizedReason.includes("no valid work source")
  ) {
    return "work-source-missing";
  }
  if (
    normalizedReason.includes("루트 템플릿 경로") ||
    normalizedReason.includes("template path") ||
    normalizedReason.includes("knowledge-base/") ||
    normalizedReason.includes("rag-agent-core/")
  ) {
    return "template-path-forbidden";
  }
  if (
    normalizedReason.includes("git 상태") ||
    normalizedReason.includes("git 실행 전 상태를 읽지 못") ||
    normalizedReason.includes("git 실행 후 상태를 읽지 못") ||
    normalizedReason.includes("repository")
  ) {
    return "git-state-unavailable";
  }
  if (item.requiresUserApproval) {
    return "approval-user-final";
  }
  if (normalizedReason.includes("실행 시간 초과") || normalizedReason.includes("timeout")) {
    return "cli-timeout";
  }
  if (normalizedReason.includes("실행 취소") || normalizedReason.includes("cancel")) {
    return "cli-cancelled";
  }
  if (
    normalizedReason.includes("non-zero exit") ||
    normalizedReason.includes("exit status") ||
    normalizedReason.includes("exit code")
  ) {
    return "cli-nonzero";
  }

  return "generic";
}
