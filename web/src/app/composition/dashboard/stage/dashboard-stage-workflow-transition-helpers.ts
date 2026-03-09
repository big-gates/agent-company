import type { RuntimeEvent } from "@/features/runtime-control/model/runtime-types";
import {
  type StageTransition,
  parseTransitionKey,
} from "@/features/runtime-control/model/runtime-stage";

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

export function isUserApprovalBlockedSource(source?: string): boolean {
  const normalizedSource = normalizeBlockedEventSource(source);
  if (!normalizedSource) {
    return false;
  }

  return /^approval-gate-user(?:-final(?:-approval)?)?$/.test(normalizedSource);
}

export function inferBlockedTransitionFromSource(
  source?: string,
): StageTransition | null {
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
