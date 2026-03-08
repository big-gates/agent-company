import {
  ACTIVITY_HISTORY_LIMIT,
  ACTIVITY_RECENT_MS,
} from "@/app/composition/dashboard/dashboard-defaults";
import {
  formatRelativeTime,
  toFriendlyActivityMemo,
  toFriendlyActivityStageLabel,
  truncateMessage,
} from "@/app/composition/dashboard/dashboard-runtime-presentation";
import type { Agent } from "@/features/agent-management/model/types";
import type {
  RuntimeEvent,
  RuntimeSocketMessage,
} from "@/features/runtime-control/model/runtime-types";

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
      return !(
        previous.timestamp === event.timestamp &&
        previous.message === event.message
      );
    })
    .slice(0, ACTIVITY_HISTORY_LIMIT);
}

export function isRuntimeSocketMessage(value: unknown): value is RuntimeSocketMessage {
  if (!value || typeof value !== "object") {
    return false;
  }

  return "type" in value && typeof value.type === "string";
}

export function toAgentActivityEvent(
  message: Extract<RuntimeSocketMessage, { type: "runtime:agent_stream" }>,
): RuntimeEvent {
  const stream = message.payload.stream;

  return {
    timestamp: message.payload.timestamp,
    level: stream === "stderr" ? "warning" : "info",
    stage: stream.toUpperCase(),
    agent: message.payload.agent,
    workdir: message.payload.workdir,
    workId: message.payload.requestId,
    operatingMode: "adaptive",
    riskLevel: stream === "stderr" ? "high" : "unknown",
    policyHash: "unknown",
    message: message.payload.content,
    source: "runtime:agent_stream",
  };
}

export function buildAgentExecutionSnapshots({
  activityNowMs,
  agentActivityHistoryMap,
  agentBusy,
  agentEventsMap,
  agents,
}: {
  activityNowMs: number;
  agentActivityHistoryMap: Record<string, RuntimeEvent[]>;
  agentBusy: Record<string, string>;
  agentEventsMap: Record<string, RuntimeEvent>;
  agents: Agent[] | undefined;
}): AgentExecutionSnapshot[] {
  const statusPriority: Record<AgentExecutionStatus, number> = {
    busy: 0,
    active: 1,
    idle: 2,
  };

  return (agents ?? [])
    .map((agent) => {
      const latestEvent = agentEventsMap[agent.id] ?? agentEventsMap[agent.roleName];
      const mergedHistory = mergeActivityHistory(
        agentActivityHistoryMap,
        agent.id,
        agent.roleName,
      );
      const busyRequestId = agentBusy[agent.id];
      const eventTimestampMs = latestEvent ? Date.parse(latestEvent.timestamp) : Number.NaN;
      const isRecentEvent =
        Number.isFinite(eventTimestampMs) &&
        activityNowMs - eventTimestampMs <= ACTIVITY_RECENT_MS;

      let status: AgentExecutionStatus = "idle";
      if (busyRequestId) {
        status = "busy";
      } else if (isRecentEvent) {
        status = "active";
      }

      const stageLabel = toFriendlyActivityStageLabel(latestEvent?.stage);
      const shortMessage = latestEvent
        ? truncateMessage(toFriendlyActivityMemo(latestEvent), 58)
        : "";
      const workRef = latestEvent?.workId || busyRequestId || "";
      const detailParts: string[] = [];

      if (workRef) {
        detailParts.push(`업무 번호: ${workRef}`);
      }
      if (shortMessage) {
        detailParts.push(`진행 메모: ${shortMessage}`);
      }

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
        detail:
          detailParts.length > 0
            ? detailParts.join(" · ")
            : "지금은 다음 지시를 기다리고 있어요.",
        updatedAgo: latestEvent
          ? formatRelativeTime(latestEvent.timestamp, activityNowMs)
          : "업데이트 없음",
        workRef,
        history: mergedHistory,
      };
    })
    .sort((a, b) => {
      const priorityDiff = statusPriority[a.status] - statusPriority[b.status];
      if (priorityDiff !== 0) {
        return priorityDiff;
      }

      return a.agentId.localeCompare(b.agentId);
    });
}

export function buildExecutionStatusCounts(
  agentExecutionSnapshots: AgentExecutionSnapshot[],
) {
  return agentExecutionSnapshots.reduce(
    (acc, snapshot) => {
      acc.total += 1;
      acc[snapshot.status] += 1;
      return acc;
    },
    { total: 0, busy: 0, active: 0, idle: 0 },
  );
}

export function buildBranchColorMap(agents: Agent[] | undefined) {
  const groupIds = Array.from(
    new Set((agents ?? []).map((agent) => agent.groupId).filter(Boolean)),
  );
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
