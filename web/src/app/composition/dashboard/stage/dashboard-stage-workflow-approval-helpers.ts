import type { RuntimeEvent } from "@/features/runtime-control/model/runtime-types";
import type { StageTransition } from "@/features/runtime-control/model/runtime-stage";

import type { StageInboxItem } from "./dashboard-stage-workflow-types";
import {
  isUserApprovalBlockedSource,
} from "./dashboard-stage-workflow-blocked-source-helpers";

export function parseApprovalFlag(value: unknown): boolean | null {
  if (typeof value === "boolean") {
    return value;
  }

  if (typeof value === "number") {
    if (value === 1) {
      return true;
    }
    if (value === 0) {
      return false;
    }
    return null;
  }

  if (typeof value !== "string") {
    return null;
  }

  const normalized = value.trim().toLowerCase();
  if (!normalized) {
    return null;
  }

  if (
    normalized === "true" ||
    normalized === "1" ||
    normalized === "yes" ||
    normalized === "y" ||
    normalized === "on" ||
    normalized === "t"
  ) {
    return true;
  }
  if (
    normalized === "false" ||
    normalized === "0" ||
    normalized === "no" ||
    normalized === "n" ||
    normalized === "off" ||
    normalized === "f"
  ) {
    return false;
  }

  return null;
}

export function readRequiresUserApprovalRaw(event: RuntimeEvent): unknown {
  if (event.requiresUserApproval !== undefined) {
    return event.requiresUserApproval;
  }

  return (event as RuntimeEvent & { requires_user_approval?: unknown })
    .requires_user_approval;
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
