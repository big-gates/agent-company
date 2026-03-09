import { normalizeExecutionStage } from "@/features/runtime-control/model/runtime-stage";
import type { RuntimeEvent } from "@/features/runtime-control/model/runtime-types";
import {
  ACTIVITY_MEMO_PRESET_GROUPS,
  matchesActivityMemoPresetGroup,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-activity-memo-preset-groups";

export function toFriendlyActivityMemoFallback(stage?: string | null) {
  const normalized = normalizeExecutionStage(stage);
  if (normalized === "PLAN") {
    return "목표와 실행 계획을 정리하고 있어요.";
  }
  if (normalized === "WORK") {
    return "실제 작업을 진행하고 있어요.";
  }
  if (normalized === "REVIEW") {
    return "작업 결과를 점검하고 있어요.";
  }
  if (normalized === "COMPOUND") {
    return "결과를 모아 다음 실행을 준비하고 있어요.";
  }
  return "진행 내용을 정리 중이에요.";
}

export function resolvePresetFriendlyActivityMemo(
  event: RuntimeEvent,
  lowerMessage: string,
) {
  return (
    ACTIVITY_MEMO_PRESET_GROUPS.find((group) =>
      matchesActivityMemoPresetGroup(event, lowerMessage, group),
    )?.message ?? null
  );
}
