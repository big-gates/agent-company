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
  normalizeBlockedEventSource,
} from "./dashboard-stage-workflow-transition-helpers";
export {
  isApprovalGateBlockedItem,
  normalizeBlockedEventSource,
  resolveBlockedRequiresUserApproval,
} from "./dashboard-stage-workflow-transition-helpers";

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
