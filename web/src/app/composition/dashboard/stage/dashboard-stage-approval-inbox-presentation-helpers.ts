import type {
  DashboardApprovalInboxItem,
} from "@/app/composition/dashboard/approval/dashboard-approval-inbox";
import {
  formatRelativeTime,
  truncateMessage,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-presentation";
import {
  buildBlockedGuide,
  buildStageDirectiveTemplate,
  resolveInboxTransition,
  type StageInboxItem,
} from "@/app/composition/dashboard/stage/dashboard-stage-workflow";

type BuildDashboardApprovalInboxItemsParams = {
  inbox: StageInboxItem[];
  activeStatus: string;
  activityNowMs: number;
  activeApprovalItemId: string | null;
  isApproving: boolean;
  onDraftDirective: (directiveTemplate: string, item: StageInboxItem) => void;
  onApprove: (item: StageInboxItem) => void;
};

function resolveApprovalInboxStageLabel(item: StageInboxItem) {
  if (item.stage !== "BLOCKED") {
    return item.stage;
  }

  return item.fromStage && item.toStage
    ? `${item.fromStage} → ${item.toStage}`
    : "승인 대기";
}

function resolveApprovalInboxDirectiveTemplate(
  item: StageInboxItem,
  activeStatus: string,
) {
  const blockedGuide = item.stage === "BLOCKED" ? buildBlockedGuide(item) : null;
  const templateStage = item.stage === "BLOCKED" ? "REVIEW" : item.stage;
  const directiveTemplate = blockedGuide
    ? blockedGuide.directiveTemplate
    : buildStageDirectiveTemplate(templateStage, {
        workId: item.workId,
        title: item.title,
        status: activeStatus,
      });

  return { blockedGuide, directiveTemplate };
}

function buildDashboardApprovalInboxItem({
  activeApprovalItemId,
  activeStatus,
  activityNowMs,
  isApproving,
  item,
  onApprove,
  onDraftDirective,
}: {
  activeApprovalItemId: string | null;
  activeStatus: string;
  activityNowMs: number;
  isApproving: boolean;
  item: StageInboxItem;
  onDraftDirective: (directiveTemplate: string, item: StageInboxItem) => void;
  onApprove: (item: StageInboxItem) => void;
}): DashboardApprovalInboxItem {
  const transition = resolveInboxTransition(item);
  const { blockedGuide, directiveTemplate } = resolveApprovalInboxDirectiveTemplate(
    item,
    activeStatus,
  );

  return {
    id: item.id,
    level: item.level,
    stageLabel: resolveApprovalInboxStageLabel(item),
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
}

export function buildDashboardApprovalInboxItems({
  inbox,
  activeStatus,
  activityNowMs,
  activeApprovalItemId,
  isApproving,
  onDraftDirective,
  onApprove,
}: BuildDashboardApprovalInboxItemsParams): DashboardApprovalInboxItem[] {
  return inbox.map((item) =>
    buildDashboardApprovalInboxItem({
      activeApprovalItemId,
      activeStatus,
      activityNowMs,
      isApproving,
      item,
      onApprove,
      onDraftDirective,
    }),
  );
}
