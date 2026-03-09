import {
  ACTIVITY_HISTORY_LIMIT,
  ACTIVITY_RECENT_MS,
} from "@/app/composition/dashboard/advanced-controls/dashboard-defaults";
import {
  formatRelativeTime,
  toFriendlyActivityMemo,
  toFriendlyActivityStageLabel,
  truncateMessage,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-presentation";
import type { Agent } from "@/features/agent-management/model/types";
import type { RuntimeEvent } from "@/features/runtime-control/model/runtime-types";

export type AgentExecutionStatus = "busy" | "active" | "idle";

export type AgentExecutionSnapshot = {
  agentId: string;
  status: AgentExecutionStatus;
  statusLabel: string;
  statusColor: string;
  headline: string;
  detail: string;
  updatedAgo: string;
  workRef: string;
  history: RuntimeEvent[];
};

const BRANCH_COLORS = ["#818cf8", "#34d399", "#fbbf24", "#f87171", "#60a5fa", "#a78bfa"];

const EXECUTION_STATUS_PRIORITY: Record<AgentExecutionStatus, number> = {
  busy: 0,
  active: 1,
  idle: 2,
};

function mergeActivityHistory(
  agentActivityHistoryMap: Record<string, RuntimeEvent[]>,
  agentId: string,
  roleName: string,
) {
  const historyFromId = agentActivityHistoryMap[agentId] ?? [];
  const historyFromRole = agentActivityHistoryMap[roleName] ?? [];

  return [...historyFromId, ...historyFromRole]
    .sort(
      (a, b) =>
        Date.parse(b.timestamp || "1970-01-01T00:00:00Z") -
        Date.parse(a.timestamp || "1970-01-01T00:00:00Z"),
    )
    .filter((event, index, array) => {
      if (index === 0) {
        return true;
      }

      const previous = array[index - 1];
      return !(previous.timestamp === event.timestamp && previous.message === event.message);
    })
    .slice(0, ACTIVITY_HISTORY_LIMIT);
}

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

export function buildAgentExecutionSnapshot({
  activityNowMs,
  agent,
  agentActivityHistoryMap,
  agentBusy,
  agentEventsMap,
}: {
  activityNowMs: number;
  agent: Agent;
  agentActivityHistoryMap: Record<string, RuntimeEvent[]>;
  agentBusy: Record<string, string>;
  agentEventsMap: Record<string, RuntimeEvent>;
}): AgentExecutionSnapshot {
  const latestEvent = agentEventsMap[agent.id] ?? agentEventsMap[agent.roleName];
  const history = mergeActivityHistory(agentActivityHistoryMap, agent.id, agent.roleName);
  const busyRequestId = agentBusy[agent.id];
  const status = resolveAgentExecutionStatus(activityNowMs, busyRequestId, latestEvent);
  const { detail, workRef } = buildAgentExecutionDetail(busyRequestId, latestEvent);
  const stageLabel = toFriendlyActivityStageLabel(latestEvent?.stage);

  return {
    agentId: agent.id,
    status,
    statusLabel:
      status === "busy" ? "진행 중" : status === "active" ? "업데이트 중" : "대기 중",
    statusColor:
      status === "busy" ? "#38bdf8" : status === "active" ? "#4ade80" : "#94a3b8",
    headline: busyRequestId
      ? "지시를 받아 업무를 진행하고 있어요."
      : latestEvent
        ? `${stageLabel} 단계를 진행하고 있어요.`
        : "새로운 지시를 기다리고 있어요.",
    detail,
    updatedAgo: latestEvent
      ? formatRelativeTime(latestEvent.timestamp, activityNowMs)
      : "업데이트 없음",
    workRef,
    history,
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

export function buildBranchColorMap(agents: Agent[] | undefined) {
  const groupIds = Array.from(new Set((agents ?? []).map((agent) => agent.groupId).filter(Boolean)));
  const colorMap: Record<string, string> = {};

  groupIds.forEach((groupId, index) => {
    const color = BRANCH_COLORS[index % BRANCH_COLORS.length];
    (agents ?? [])
      .filter((agent) => agent.groupId === groupId)
      .forEach((agent) => {
        colorMap[agent.id] = color;
      });
  });

  return colorMap;
}
