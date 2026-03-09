import type { RuntimeEvent } from "@/features/runtime-control/model/runtime-types";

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
