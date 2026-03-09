import {
  isDashboardAdvancedOptionLocked,
  shouldShowDashboardAdvancedRecoveryWarning,
} from "@/app/composition/dashboard/stage/dashboard-stage-coordination-helpers";
import {
  buildDashboardApprovalInboxItems,
  buildDashboardCycleStageItems,
  buildStageSummaryText,
} from "@/app/composition/dashboard/stage/dashboard-stage-presentation";
import type { DashboardRuntimeStageContext } from "@/app/composition/dashboard/runtime/dashboard-runtime-stage-context";
import type { StageInboxItem } from "@/app/composition/dashboard/stage/dashboard-stage-workflow";

interface BuildDashboardStageCoordinationPresentationParams {
  activeApprovalItemId: string | null;
  activityNowMs: number;
  approveInboxItem: (item: StageInboxItem) => void;
  isApproving: boolean;
  runtimeStageContext: DashboardRuntimeStageContext;
  setDirectiveInstruction: (directive: string) => void;
  setDirectiveMessage: (message: string) => void;
}

function buildDashboardApprovalDraftSelectedMessage(item: StageInboxItem) {
  return `${item.workId} 대응 지시 템플릿을 입력했습니다.`;
}

export function buildDashboardStageCoordinationPresentation({
  activeApprovalItemId,
  activityNowMs,
  approveInboxItem,
  isApproving,
  runtimeStageContext,
  setDirectiveInstruction,
  setDirectiveMessage,
}: BuildDashboardStageCoordinationPresentationParams) {
  return {
    approvalInboxItems: buildDashboardApprovalInboxItems({
      inbox: runtimeStageContext.inbox,
      activeStatus: runtimeStageContext.activeStatus,
      activityNowMs,
      activeApprovalItemId,
      isApproving,
      onDraftDirective: (directiveTemplate, item) => {
        setDirectiveInstruction(directiveTemplate);
        setDirectiveMessage(buildDashboardApprovalDraftSelectedMessage(item));
      },
      onApprove: approveInboxItem,
    }),
    cycleStageItems: buildDashboardCycleStageItems(runtimeStageContext),
    isAdvancedOptionLocked: isDashboardAdvancedOptionLocked(runtimeStageContext),
    shouldShowAdvancedRecoveryWarning:
      shouldShowDashboardAdvancedRecoveryWarning(runtimeStageContext),
    stageSummaryText: buildStageSummaryText(runtimeStageContext.stageSummary),
  };
}
