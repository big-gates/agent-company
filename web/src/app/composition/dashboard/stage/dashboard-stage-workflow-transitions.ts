import type { RuntimeEvent } from "@/features/runtime-control/model/runtime-types";
import {
  type StageTransition,
  extractTransitionKeyFromReason,
  hasRequiredTransitionEventFields,
  inferDefaultTransition,
  parseTransitionKey,
  resolveTransitionFromEventFields,
} from "@/features/runtime-control/model/runtime-stage";

import type { StageInboxItem } from "./dashboard-stage-workflow-types";
import {
  inferBlockedTransitionFromSource,
  isUserApprovalBlockedSource,
  normalizeBlockedEventSource,
  parseApprovalFlag,
  readRequiresUserApprovalRaw,
} from "./dashboard-stage-workflow-transition-helpers";

export { normalizeBlockedEventSource } from "./dashboard-stage-workflow-transition-helpers";

export function resolveInboxTransition(item: StageInboxItem): StageTransition | null {
  const structuredTransition = resolveTransitionFromEventFields(item);
  const isBlockedStructuredTransitionTrusted =
    item.stage !== "BLOCKED" || item.hasRequiredStructuredFields === true;
  if (
    structuredTransition &&
    isBlockedStructuredTransitionTrusted &&
    hasRequiredTransitionEventFields(item, {
      requireApprovalFlag: item.stage === "BLOCKED",
    })
  ) {
    return structuredTransition;
  }

  if (item.stage !== "BLOCKED") {
    return inferDefaultTransition(item.stage);
  }

  return null;
}

export function resolveBlockedTransition(event: RuntimeEvent): StageTransition | null {
  const structuredTransition = resolveTransitionFromEventFields(event);
  const hasCompleteStructuredFields =
    structuredTransition &&
    hasRequiredTransitionEventFields(event, { requireApprovalFlag: true });
  if (structuredTransition && hasCompleteStructuredFields) {
    return structuredTransition;
  }

  const reasonTransitionKey = extractTransitionKeyFromReason(event.message);
  if (reasonTransitionKey) {
    const parsed = parseTransitionKey(reasonTransitionKey);
    if (parsed) {
      return parsed;
    }
  }

  const inferredFromSource = inferBlockedTransitionFromSource(event.source);
  if (inferredFromSource) {
    return inferredFromSource;
  }

  return null;
}

export function resolveBlockedRequiresUserApproval(
  event: RuntimeEvent,
  blockedTransition: StageTransition | null,
): boolean {
  const explicitFlag = parseApprovalFlag(readRequiresUserApprovalRaw(event));
  if (explicitFlag !== null) {
    return explicitFlag;
  }
  if (blockedTransition?.transitionKey === "COMPOUND->CYCLE_END") {
    return true;
  }
  if (isUserApprovalBlockedSource(event.source)) {
    return true;
  }
  const normalizedMessage = event.message.toLowerCase();
  return (
    normalizedMessage.includes("user final approval") ||
    normalizedMessage.includes("사용자 최종 승인")
  );
}

export function isApprovalGateBlockedItem(item: StageInboxItem): boolean {
  if (item.stage !== "BLOCKED") {
    return false;
  }
  if (item.requiresUserApproval === false) {
    return !!(item.transitionKey || (item.fromStage && item.toStage));
  }
  if (item.requiresUserApproval) {
    return true;
  }
  if (item.transitionKey || (item.fromStage && item.toStage)) {
    return true;
  }

  const normalizedReason = item.reason.trim().toLowerCase();
  return normalizedReason.includes("approval") || normalizedReason.includes("승인");
}
