import type { RuntimeEvent } from "@/features/runtime-control/model/runtime-types";
import {
  isTechnicalActivityMemo,
  sanitizeFriendlyActivityMemo,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-activity-memo-cleanup-helpers";
import {
  resolvePresetFriendlyActivityMemo,
  toFriendlyActivityMemoFallback,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-activity-memo-classification-helpers";

export function toFriendlyActivityMemo(event?: RuntimeEvent | null) {
  if (!event) {
    return "";
  }

  const raw = event.message?.trim() ?? "";
  if (!raw) {
    return toFriendlyActivityMemoFallback(event.stage);
  }

  const presetMessage = resolvePresetFriendlyActivityMemo(event, raw.toLowerCase());
  if (presetMessage) {
    return presetMessage;
  }

  const cleaned = sanitizeFriendlyActivityMemo(raw);

  if (!cleaned) {
    return toFriendlyActivityMemoFallback(event.stage);
  }

  if (isTechnicalActivityMemo(cleaned)) {
    return toFriendlyActivityMemoFallback(event.stage);
  }

  return cleaned;
}
