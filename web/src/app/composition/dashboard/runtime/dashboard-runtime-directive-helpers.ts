import type { SimpleDirectiveDraftEditable } from "@/app/composition/dashboard/directive/dashboard-directive-hero-types";
import { splitSimpleDraftItems } from "@/app/composition/dashboard/runtime/dashboard-storage";

export function toDirectiveDueBy(hours: number) {
  return new Date(Date.now() + hours * 60 * 60 * 1000).toISOString();
}

export function buildDirectiveInstructionFromSimpleDraft(
  sourceInstruction: string,
  editable: SimpleDirectiveDraftEditable,
) {
  const lines = [sourceInstruction.trim()];
  const goal = editable.goal.trim();
  const targetFiles = splitSimpleDraftItems(editable.targetFilesText, 8);
  const verificationCommands = splitSimpleDraftItems(
    editable.verificationCommandsText,
    8,
  );
  const nonGoals = splitSimpleDraftItems(editable.nonGoalsText, 6);

  if (goal) {
    lines.push(`goal: ${goal}`);
  }
  if (targetFiles.length > 0) {
    lines.push(`targetFiles: ${targetFiles.join(", ")}`);
  }
  if (verificationCommands.length > 0) {
    lines.push(`verificationCommands: ${verificationCommands.join(", ")}`);
  }
  if (nonGoals.length > 0) {
    lines.push(`nonGoals: ${nonGoals.join(", ")}`);
  }

  return lines.join("\n");
}

export function toUiErrorMessage(error: unknown, fallback: string) {
  if (error instanceof Error && error.message.trim()) {
    return error.message;
  }

  return fallback;
}

export function isAutoFollowUpNonRetryableError(message: string) {
  const normalized = message.toLowerCase();
  return (
    normalized.includes("런타임 api 호출 실패 (400,") ||
    normalized.includes("런타임 api 호출 실패 (401,") ||
    normalized.includes("런타임 api 호출 실패 (403,") ||
    normalized.includes("런타임 api 호출 실패 (404,") ||
    normalized.includes("런타임 api 호출 실패 (409,") ||
    normalized.includes("검증 실패:")
  );
}
