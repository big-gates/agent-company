import {
  formatRelativeTime,
  toFriendlyActivityMemo,
  toFriendlyActivityStageLabel,
  truncateMessage,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-presentation";
import type { RuntimeEvent } from "@/features/runtime-control/model/runtime-types";

export function buildAgentExecutionDetail(
  busyRequestId: string | undefined,
  latestEvent: RuntimeEvent | undefined,
) {
  const shortMessage = latestEvent ? truncateMessage(toFriendlyActivityMemo(latestEvent), 58) : "";
  const workRef = latestEvent?.workId || busyRequestId || "";
  const detailParts: string[] = [];

  if (workRef) {
    detailParts.push(`업무 번호: ${workRef}`);
  }
  if (shortMessage) {
    detailParts.push(`진행 메모: ${shortMessage}`);
  }

  return {
    detail:
      detailParts.length > 0
        ? detailParts.join(" · ")
        : "지금은 다음 지시를 기다리고 있어요.",
    workRef,
  };
}

export function resolveAgentExecutionHeadline(
  busyRequestId: string | undefined,
  latestEvent: RuntimeEvent | undefined,
) {
  if (busyRequestId) {
    return "지시를 받아 업무를 진행하고 있어요.";
  }
  if (!latestEvent) {
    return "새로운 지시를 기다리고 있어요.";
  }

  const stageLabel = toFriendlyActivityStageLabel(latestEvent.stage);
  return `${stageLabel} 단계를 진행하고 있어요.`;
}

export function resolveAgentExecutionUpdatedAgo(
  activityNowMs: number,
  latestEvent: RuntimeEvent | undefined,
) {
  return latestEvent
    ? formatRelativeTime(latestEvent.timestamp, activityNowMs)
    : "업데이트 없음";
}
