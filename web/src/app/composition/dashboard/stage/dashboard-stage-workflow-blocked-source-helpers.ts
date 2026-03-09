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
