import { truncateMessage } from "@/app/composition/dashboard/dashboard-runtime-presentation";
import {
  resolveBlockedRequiresUserApproval,
  resolveBlockedTransition,
  type StageInboxItem,
  type StageInboxLevel,
} from "@/app/composition/dashboard/dashboard-stage-workflow";
import type { RuntimeEvent } from "@/features/runtime-control/model/runtime-types";
import {
  hasRequiredTransitionEventFields,
  inferDefaultTransition,
  resolveStageFromTaskStatus,
} from "@/features/runtime-control/model/runtime-stage";

type StandardInboxStage = "PLAN" | "WORK" | "REVIEW";

type StageInboxTransition = Pick<StageInboxItem, "fromStage" | "toStage" | "transitionKey">;

const STANDARD_STAGE_METADATA: Record<
  StandardInboxStage,
  {
    idPrefix: string;
    level: StageInboxLevel;
    reason: string;
  }
> = {
  PLAN: {
    idPrefix: "plan",
    level: "attention",
    reason: "PLAN 확정 여부를 확인하고 WORK 진입 승인 필요",
  },
  WORK: {
    idPrefix: "work",
    level: "info",
    reason: "WORK 실행 중입니다. 자동 승인과 별개로 작업이 끝나면 REVIEW 단계로 이동합니다.",
  },
  REVIEW: {
    idPrefix: "review",
    level: "attention",
    reason: "REVIEW 증빙 확인 후 승인 또는 재작업 지시 필요",
  },
};

type BuildInboxItemParams = {
  event: RuntimeEvent;
  workId: string;
  idPrefix: string;
  stage: StageInboxItem["stage"];
  level: StageInboxLevel;
  reason: string;
  transition?: StageInboxTransition;
  rawReason?: string;
  source?: string;
  requiresUserApproval?: boolean;
  hasRequiredStructuredFields: boolean;
};

function buildStageInboxItem({
  event,
  workId,
  idPrefix,
  stage,
  level,
  reason,
  transition,
  rawReason,
  source,
  requiresUserApproval,
  hasRequiredStructuredFields,
}: BuildInboxItemParams): StageInboxItem {
  return {
    id: `${idPrefix}-${workId}-${event.timestamp}`,
    stage,
    level,
    workId,
    title: event.title?.trim() || workId,
    reason: truncateMessage(reason, 110),
    rawReason,
    source,
    updatedAt: event.timestamp,
    fromStage: transition?.fromStage,
    toStage: transition?.toStage,
    transitionKey: transition?.transitionKey,
    requiresUserApproval,
    hasRequiredStructuredFields,
  };
}

export function buildStandardStageInboxItem(
  stage: StandardInboxStage,
  event: RuntimeEvent,
  workId: string,
): StageInboxItem {
  const metadata = STANDARD_STAGE_METADATA[stage];

  return buildStageInboxItem({
    event,
    workId,
    idPrefix: metadata.idPrefix,
    stage,
    level: metadata.level,
    reason: metadata.reason,
    transition: inferDefaultTransition(stage) ?? undefined,
    hasRequiredStructuredFields: true,
    requiresUserApproval: false,
  });
}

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
