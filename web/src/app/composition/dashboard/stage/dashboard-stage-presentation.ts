import type {
  DashboardCycleStageItem,
} from "@/app/composition/dashboard/stage/dashboard-cycle-overview";
import {
  truncateMessage,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-presentation";
import type { DashboardRuntimeStageContext } from "@/app/composition/dashboard/runtime/dashboard-runtime-stage-context";
import {
  STAGE_GUIDES,
} from "@/app/composition/dashboard/stage/dashboard-stage-workflow";
import { EXECUTION_STAGES } from "@/features/runtime-control/model/runtime-stage";
export {
  buildDashboardApprovalInboxItems,
} from "@/app/composition/dashboard/stage/dashboard-stage-approval-inbox-presentation-helpers";

export function buildDashboardCycleStageItems(
  runtimeStageContext: DashboardRuntimeStageContext,
): DashboardCycleStageItem[] {
  return EXECUTION_STAGES.map((stage) => ({
    stage,
    label: STAGE_GUIDES[stage].label,
    progress: runtimeStageContext.stageProgress[stage],
    ceoAction: STAGE_GUIDES[stage].ceoAction,
  }));
}

export function buildStageSummaryText(stageSummary: string): string | null {
  return stageSummary ? truncateMessage(stageSummary, 100) : null;
}

export function buildAutoFollowUpHintText(
  autoFollowUpEnabled: boolean,
  autoFollowUpStopAfterCurrent: boolean,
): string | null {
  if (!autoFollowUpEnabled) {
    return null;
  }

  return autoFollowUpStopAfterCurrent
    ? "자동 연쇄 실행 OFF 예약: 현재 실행 중인 1건 완료 후 중지합니다."
    : "자동 연쇄 실행 ON: 중간에 OFF로 바꾸기 전까지, 후속 제안이 감지되면 자동으로 실행합니다.";
}
