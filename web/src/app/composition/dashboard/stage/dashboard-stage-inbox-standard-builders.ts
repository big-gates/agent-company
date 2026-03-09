import type { StageInboxItem } from "@/app/composition/dashboard/stage/dashboard-stage-workflow";
import {
  buildStageInboxItem,
  STANDARD_STAGE_METADATA,
  type StandardInboxStage,
} from "@/app/composition/dashboard/stage/dashboard-stage-inbox-builder-shared";
import type { RuntimeEvent } from "@/features/runtime-control/model/runtime-types";
import { inferDefaultTransition } from "@/features/runtime-control/model/runtime-stage";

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
