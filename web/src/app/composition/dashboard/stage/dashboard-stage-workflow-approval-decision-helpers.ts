import type { RuntimeEvent } from "@/features/runtime-control/model/runtime-types";
import type { StageTransition } from "@/features/runtime-control/model/runtime-stage";

import type { StageInboxItem } from "./dashboard-stage-workflow-types";
import {
  isUserApprovalBlockedSource,
} from "./dashboard-stage-workflow-blocked-source-helpers";
import {
  parseApprovalFlag,
  readRequiresUserApprovalRaw,
} from "./dashboard-stage-workflow-approval-flag-helpers";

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
