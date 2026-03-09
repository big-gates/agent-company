import { ACTIVITY_RECENT_MS } from "@/app/composition/dashboard/advanced-controls/dashboard-defaults";
import {
  formatRelativeTime,
  toFriendlyActivityMemo,
  toFriendlyActivityStageLabel,
  truncateMessage,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-presentation";
import type {
  AgentExecutionSnapshot,
  AgentExecutionStatus,
  AgentExecutionSummary,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-execution-snapshot-model";
import type { RuntimeEvent } from "@/features/runtime-control/model/runtime-types";

const EXECUTION_STATUS_PRIORITY: Record<AgentExecutionStatus, number> = {
  busy: 0,
  active: 1,
  idle: 2,
};

function resolveAgentExecutionStatus(
  activityNowMs: number,
  busyRequestId: string | undefined,
  latestEvent: RuntimeEvent | undefined,
): AgentExecutionStatus {
  if (busyRequestId) {
    return "busy";
  }

  const eventTimestampMs = latestEvent ? Date.parse(latestEvent.timestamp) : Number.NaN;
  const isRecentEvent =
    Number.isFinite(eventTimestampMs) && activityNowMs - eventTimestampMs <= ACTIVITY_RECENT_MS;

  return isRecentEvent ? "active" : "idle";
}

function buildAgentExecutionDetail(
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

function resolveAgentExecutionStatusLabel(status: AgentExecutionStatus) {
  if (status === "busy") {
    return "진행 중";
  }
  if (status === "active") {
    return "업데이트 중";
  }
  return "대기 중";
}

function resolveAgentExecutionStatusColor(status: AgentExecutionStatus) {
  if (status === "busy") {
    return "#38bdf8";
  }
  if (status === "active") {
    return "#4ade80";
  }
  return "#94a3b8";
}

function resolveAgentExecutionHeadline(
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

export function buildAgentExecutionSummary({
  activityNowMs,
  busyRequestId,
  latestEvent,
}: {
  activityNowMs: number;
  busyRequestId: string | undefined;
  latestEvent: RuntimeEvent | undefined;
}): AgentExecutionSummary {
  const status = resolveAgentExecutionStatus(activityNowMs, busyRequestId, latestEvent);
  const { detail, workRef } = buildAgentExecutionDetail(busyRequestId, latestEvent);

  return {
    status,
    statusLabel: resolveAgentExecutionStatusLabel(status),
    statusColor: resolveAgentExecutionStatusColor(status),
    headline: resolveAgentExecutionHeadline(busyRequestId, latestEvent),
    detail,
    updatedAgo: latestEvent
      ? formatRelativeTime(latestEvent.timestamp, activityNowMs)
      : "업데이트 없음",
    workRef,
  };
}

export function compareAgentExecutionSnapshots(
  left: AgentExecutionSnapshot,
  right: AgentExecutionSnapshot,
) {
  const priorityDiff =
    EXECUTION_STATUS_PRIORITY[left.status] - EXECUTION_STATUS_PRIORITY[right.status];
  if (priorityDiff !== 0) {
    return priorityDiff;
  }

  return left.agentId.localeCompare(right.agentId);
}
