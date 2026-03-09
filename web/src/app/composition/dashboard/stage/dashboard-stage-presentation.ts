import type {
  DashboardApprovalInboxItem,
} from "@/app/composition/dashboard/approval/dashboard-approval-inbox";
import type {
  DashboardCycleStageItem,
} from "@/app/composition/dashboard/stage/dashboard-cycle-overview";
import {
  formatRelativeTime,
  truncateMessage,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-presentation";
import type { DashboardRuntimeStageContext } from "@/app/composition/dashboard/runtime/dashboard-runtime-stage-context";
import {
  STAGE_GUIDES,
  buildBlockedGuide,
  buildStageDirectiveTemplate,
  resolveInboxTransition,
  type StageInboxItem,
} from "@/app/composition/dashboard/stage/dashboard-stage-workflow";
import { EXECUTION_STAGES } from "@/features/runtime-control/model/runtime-stage";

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

type BuildDashboardApprovalInboxItemsParams = {
  inbox: StageInboxItem[];
  activeStatus: string;
  activityNowMs: number;
  activeApprovalItemId: string | null;
  isApproving: boolean;
  onDraftDirective: (directiveTemplate: string, item: StageInboxItem) => void;
  onApprove: (item: StageInboxItem) => void;
};

export function buildDashboardApprovalInboxItems({
  inbox,
  activeStatus,
  activityNowMs,
  activeApprovalItemId,
  isApproving,
  onDraftDirective,
  onApprove,
}: BuildDashboardApprovalInboxItemsParams): DashboardApprovalInboxItem[] {
  return inbox.map((item) => {
    const transition = resolveInboxTransition(item);
    const blockedGuide = item.stage === "BLOCKED" ? buildBlockedGuide(item) : null;
    const templateStage = item.stage === "BLOCKED" ? "REVIEW" : item.stage;
    const directiveTemplate = blockedGuide
      ? blockedGuide.directiveTemplate
      : buildStageDirectiveTemplate(templateStage, {
          workId: item.workId,
          title: item.title,
          status: activeStatus,
        });

    return {
      id: item.id,
      level: item.level,
      stageLabel:
        item.stage === "BLOCKED"
          ? item.fromStage && item.toStage
            ? `${item.fromStage} → ${item.toStage}`
            : "승인 대기"
          : item.stage,
      updatedAgo: formatRelativeTime(item.updatedAt, activityNowMs),
      title: truncateMessage(item.title, 60),
      workId: item.workId,
      isUserApprovalNeeded: Boolean(item.requiresUserApproval),
      blockedGuide: blockedGuide
        ? {
            ...blockedGuide,
            reasonSummary: truncateMessage(blockedGuide.reasonSummary, 160),
          }
        : null,
      canApprove: Boolean(transition),
      isApproving: isApproving && activeApprovalItemId === item.id,
      onDraftDirective: () => onDraftDirective(directiveTemplate, item),
      onApprove: () => onApprove(item),
    };
  });
}
