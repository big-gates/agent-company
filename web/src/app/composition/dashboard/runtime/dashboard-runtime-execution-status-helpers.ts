import { ACTIVITY_RECENT_MS } from "@/app/composition/dashboard/advanced-controls/dashboard-defaults";
import type {
  AgentExecutionSnapshot,
  AgentExecutionStatus,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-execution-snapshot-model";
import type { RuntimeEvent } from "@/features/runtime-control/model/runtime-types";

const EXECUTION_STATUS_PRIORITY: Record<AgentExecutionStatus, number> = {
  busy: 0,
  active: 1,
  idle: 2,
};

export function resolveAgentExecutionStatus(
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

export function resolveAgentExecutionStatusLabel(status: AgentExecutionStatus) {
  if (status === "busy") {
    return "진행 중";
  }
  if (status === "active") {
    return "업데이트 중";
  }
  return "대기 중";
}

export function resolveAgentExecutionStatusColor(status: AgentExecutionStatus) {
  if (status === "busy") {
    return "#38bdf8";
  }
  if (status === "active") {
    return "#4ade80";
  }
  return "#94a3b8";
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
