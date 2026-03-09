import { STAGE_GUIDES } from "@/app/composition/dashboard/stage/dashboard-stage-workflow";
import type { RuntimeEvent } from "@/features/runtime-control/model/runtime-types";
import { normalizeExecutionStage } from "@/features/runtime-control/model/runtime-stage";

export function toFriendlyActivityStageLabel(stage?: string | null) {
  if (!stage || !stage.trim()) {
    return "현재 업무";
  }

  const normalized = normalizeExecutionStage(stage);
  if (normalized) {
    return STAGE_GUIDES[normalized].label;
  }

  const upper = stage.toUpperCase();
  if (upper === "STDERR") {
    return "확인 필요한 업데이트";
  }

  if (upper === "STDOUT" || upper === "SYSTEM") {
    return "진행 공유";
  }

  return "현재 업무";
}

export function toFriendlyActivityHistoryLabel(event: RuntimeEvent) {
  const normalized = normalizeExecutionStage(event.stage);
  if (normalized) {
    return STAGE_GUIDES[normalized].label;
  }

  if (event.level === "warning" || event.riskLevel === "high") {
    return "확인 필요";
  }

  return "진행 메모";
}
