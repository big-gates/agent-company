import {
  resolveBlockedRequiresUserApproval,
  resolveBlockedTransition,
  type StageInboxItem,
} from "@/app/composition/dashboard/stage/dashboard-stage-workflow";
import { buildStageInboxItem } from "@/app/composition/dashboard/stage/dashboard-stage-inbox-builder-shared";
import type { RuntimeEvent } from "@/features/runtime-control/model/runtime-types";
import {
  hasRequiredTransitionEventFields,
  resolveStageFromTaskStatus,
} from "@/features/runtime-control/model/runtime-stage";
import { buildStandardStageInboxItem } from "@/app/composition/dashboard/stage/dashboard-stage-inbox-standard-builders";

export function buildBlockedStageInboxItem(
  event: RuntimeEvent,
  workId: string,
): StageInboxItem {
  const rawReason = event.message || "승인 대기 상태입니다.";
  const hasRequiredStructuredFields = hasRequiredTransitionEventFields(event, {
    requireApprovalFlag: true,
  });
  const blockedTransition = resolveBlockedTransition(event);

  return buildStageInboxItem({
    event,
    workId,
    idPrefix: "blocked",
    stage: "BLOCKED",
    level: "critical",
    reason: rawReason,
    rawReason,
    source: event.source?.trim() || undefined,
    transition: blockedTransition ?? undefined,
    requiresUserApproval: resolveBlockedRequiresUserApproval(event, blockedTransition),
    hasRequiredStructuredFields,
  });
}

export function buildBlockedStageInboxItemFromStatus(
  event: RuntimeEvent,
  workId: string,
  actualStatus: string,
): StageInboxItem | null {
  const actualStage = resolveStageFromTaskStatus(actualStatus);

  if (actualStage === "WORK" || actualStage === "REVIEW") {
    return buildStandardStageInboxItem(actualStage, event, workId);
  }

  if (actualStage !== null) {
    return null;
  }

  return buildBlockedStageInboxItem(event, workId);
}
