import type { RuntimeEvent } from "@/features/runtime-control/model/runtime-types";
import {
  type ExecutionStage,
  type StageTransition,
  extractTransitionKeyFromReason,
  hasRequiredTransitionEventFields,
  inferDefaultTransition,
  parseTransitionKey,
  resolveTransitionFromEventFields,
} from "@/features/runtime-control/model/runtime-stage";

export type StageInboxLevel = "critical" | "attention" | "info";

export type StageInboxItem = {
  id: string;
  stage: ExecutionStage | "BLOCKED";
  level: StageInboxLevel;
  workId: string;
  title: string;
  reason: string;
  rawReason?: string;
  source?: string;
  updatedAt: string;
  fromStage?: string;
  toStage?: string;
  transitionKey?: string;
  requiresUserApproval?: boolean;
  hasRequiredStructuredFields?: boolean;
};

export function normalizeBlockedEventSource(source?: string): string | null {
  if (!source) {
    return null;
  }

  const normalized = source
    .trim()
    .replace(/([a-z0-9])([A-Z])/g, "$1-$2")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/-+/g, "-")
    .replace(/^-+|-+$/g, "");
  return normalized || null;
}

function parseApprovalFlag(value: unknown): boolean | null {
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

function isUserApprovalBlockedSource(source?: string): boolean {
  const normalizedSource = normalizeBlockedEventSource(source);
  if (!normalizedSource) {
    return false;
  }

  return /^approval-gate-user(?:-final(?:-approval)?)?$/.test(normalizedSource);
}

function readRequiresUserApprovalRaw(event: RuntimeEvent): unknown {
  if (event.requiresUserApproval !== undefined) {
    return event.requiresUserApproval;
  }

  return (event as RuntimeEvent & { requires_user_approval?: unknown })
    .requires_user_approval;
}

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

function inferBlockedTransitionFromSource(source?: string): StageTransition | null {
  const normalizedSource = normalizeBlockedEventSource(source);
  if (!normalizedSource) {
    return null;
  }

  if (/^approval-gate-(user|follow-?up)$/.test(normalizedSource)) {
    return parseTransitionKey("COMPOUND->CYCLE_END");
  }

  if (/^policy-re-?approval$/.test(normalizedSource)) {
    return parseTransitionKey("PLAN->WORK");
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
