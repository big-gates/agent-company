import { truncateMessage } from "@/app/composition/dashboard/runtime/dashboard-runtime-presentation";
import type {
  StageInboxItem,
  StageInboxLevel,
} from "@/app/composition/dashboard/stage/dashboard-stage-workflow";
import type { RuntimeEvent } from "@/features/runtime-control/model/runtime-types";

export type StandardInboxStage = "PLAN" | "WORK" | "REVIEW";

export type StageInboxTransition = Pick<StageInboxItem, "fromStage" | "toStage" | "transitionKey">;

export const STANDARD_STAGE_METADATA: Record<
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

export function buildStageInboxItem({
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
