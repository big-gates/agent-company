import { type QueryClient } from "@tanstack/react-query";
import { type Dispatch, type SetStateAction, useEffect, useMemo, useRef, useState } from "react";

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
import { getRuntimeWebSocketUrl } from "@/features/runtime-control/api/runtime-api";
import type {
  RuntimeEvent,
  RuntimeSocketMessage,
} from "@/features/runtime-control/model/runtime-types";
import type { Agent } from "@/features/agent-management/model/types";
import { queryKeys } from "@/shared/api/query-keys";

type AgentExecutionStatus = "busy" | "active" | "idle";

type AgentExecutionSnapshot = {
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

type Pulse = {
  from: string;
  to: string;
  id: string;
};

type UseDashboardRuntimeActivityParams = {
  normalizedWorkdir: string;
  agents: Agent[] | undefined;
  agentBusy: Record<string, string>;
  queryClient: QueryClient;
  incrementReportRefetchKey: () => void;
  setDirectiveMessage: (message: string) => void;
  setSelectedChiefGroupId: Dispatch<SetStateAction<string>>;
};

const BRANCH_COLORS = ["#818cf8", "#34d399", "#fbbf24", "#f87171", "#60a5fa", "#a78bfa"];

function isRuntimeSocketMessage(value: unknown): value is RuntimeSocketMessage {
  if (!value || typeof value !== "object") {
    return false;
  }

  return "type" in value && typeof value.type === "string";
}

function toAgentActivityEvent(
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

export function useDashboardRuntimeActivity({
  normalizedWorkdir,
  agents,
  agentBusy,
  queryClient,
  incrementReportRefetchKey,
  setDirectiveMessage,
  setSelectedChiefGroupId,
}: UseDashboardRuntimeActivityParams) {
  const [activityNowMs, setActivityNowMs] = useState(() => Date.now());
  const [agentActivityMap, setAgentActivityMap] = useState<Record<string, RuntimeEvent>>({});
  const [agentActivityHistoryMap, setAgentActivityHistoryMap] = useState<
    Record<string, RuntimeEvent[]>
  >({});
  const [reportingPulses, setReportingPulses] = useState<Pulse[]>([]);
  const [commandPulses, setCommandPulses] = useState<Pulse[]>([]);
  const [receivingState, setReceivingState] = useState<Record<string, boolean>>({});
  const [agentProgressMap, setAgentProgressMap] = useState<Record<string, number>>({});
  const previousActivityRef = useRef<Record<string, boolean>>({});

  useEffect(() => {
    const timer = window.setInterval(() => {
      setActivityNowMs(Date.now());
    }, 15_000);

    return () => {
      window.clearInterval(timer);
    };
  }, []);

  useEffect(() => {
    setAgentActivityMap({});
    setAgentActivityHistoryMap({});
    setReportingPulses([]);
    setCommandPulses([]);
    setReceivingState({});
    setAgentProgressMap({});
    previousActivityRef.current = {};

    if (!normalizedWorkdir) {
      return;
    }

    const socket = new WebSocket(getRuntimeWebSocketUrl());

    socket.onopen = () => {
      socket.send(
        JSON.stringify({
          type: "runtime:subscribe",
          workdir: normalizedWorkdir,
        }),
      );
    };

    socket.onmessage = (event) => {
      try {
        const parsed = JSON.parse(String(event.data)) as unknown;
        if (!isRuntimeSocketMessage(parsed)) {
          return;
        }

        if (parsed.type === "runtime:snapshot" && parsed.payload.workdir) {
          queryClient.setQueryData(
            queryKeys.runtime.status(parsed.payload.workdir),
            parsed.payload,
          );
          return;
        }

        if (parsed.type === "runtime:org_chart") {
          queryClient.setQueryData(
            queryKeys.runtime.orgChart(parsed.payload.workdir),
            parsed.payload,
          );
          setSelectedChiefGroupId((previous) => {
            if (!parsed.payload.groups.length) {
              return "";
            }
            if (
              previous &&
              parsed.payload.groups.some((group) => group.groupId === previous)
            ) {
              return previous;
            }
            return (
              parsed.payload.groups.find((group) => !!group.chiefAgentId)?.groupId ||
              parsed.payload.groups[0]?.groupId ||
              ""
            );
          });
          void queryClient.invalidateQueries({
            queryKey: ["runtime", "scaling-status", parsed.payload.workdir],
          });
          void queryClient.invalidateQueries({
            queryKey: queryKeys.agents.list(parsed.payload.workdir),
          });
          return;
        }

        if (parsed.type === "runtime:agent_stream") {
          const activityEvent = toAgentActivityEvent(parsed);
          setAgentActivityMap((previous) => ({
            ...previous,
            [parsed.payload.agent]: activityEvent,
          }));
          setAgentActivityHistoryMap((previous) => {
            const history = previous[parsed.payload.agent] ?? [];
            return {
              ...previous,
              [parsed.payload.agent]: [activityEvent, ...history].slice(
                0,
                ACTIVITY_HISTORY_LIMIT,
              ),
            };
          });
          return;
        }

        if (
          parsed.type === "runtime:scaling" &&
          parsed.payload.workdir === normalizedWorkdir
        ) {
          queryClient.setQueryData(
            queryKeys.runtime.scalingStatus(
              normalizedWorkdir,
              parsed.payload.chiefGroupId,
            ),
            parsed.payload.status,
          );
          void queryClient.invalidateQueries({
            queryKey: queryKeys.agents.list(normalizedWorkdir),
          });
          void queryClient.invalidateQueries({
            queryKey: queryKeys.runtime.orgChart(normalizedWorkdir),
          });
          return;
        }

        if (
          parsed.type === "runtime:directive" &&
          parsed.payload.workdir === normalizedWorkdir
        ) {
          setDirectiveMessage(`[${parsed.payload.status}] ${parsed.payload.message}`);
        }

        if (
          parsed.type === "runtime:log" &&
          parsed.payload.workdir === normalizedWorkdir &&
          parsed.payload.line.includes("[cycle-summary] 저장 완료")
        ) {
          incrementReportRefetchKey();
        }

        if (
          parsed.type === "runtime:log" &&
          parsed.payload.workdir === normalizedWorkdir &&
          parsed.payload.stream === "progress" &&
          parsed.payload.line.startsWith("PROGRESS:")
        ) {
          const parts = parsed.payload.line.split(":");
          const pct = parts[1] ? parseInt(parts[1], 10) : Number.NaN;
          const workId = parsed.payload.workId ?? "";

          if (!Number.isNaN(pct) && pct >= 0 && pct <= 100 && workId) {
            setAgentProgressMap((previous) => ({ ...previous, [workId]: pct }));
          }
        }
      } catch {
        // no-op
      }
    };

    return () => {
      socket.close();
    };
  }, [
    incrementReportRefetchKey,
    normalizedWorkdir,
    queryClient,
    setDirectiveMessage,
    setSelectedChiefGroupId,
  ]);

  const agentEventsMap = useMemo(() => agentActivityMap, [agentActivityMap]);

  const agentExecutionSnapshots = useMemo<AgentExecutionSnapshot[]>(() => {
    const statusPriority: Record<AgentExecutionStatus, number> = {
      busy: 0,
      active: 1,
      idle: 2,
    };

    return (agents ?? [])
      .map((agent) => {
        const latestEvent = agentEventsMap[agent.id] ?? agentEventsMap[agent.roleName];
        const historyFromId = agentActivityHistoryMap[agent.id] ?? [];
        const historyFromRole = agentActivityHistoryMap[agent.roleName] ?? [];
        const mergedHistory = [...historyFromId, ...historyFromRole]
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

        const busyRequestId = agentBusy[agent.id];
        const eventTimestampMs = latestEvent
          ? Date.parse(latestEvent.timestamp)
          : Number.NaN;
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
  }, [
    activityNowMs,
    agentActivityHistoryMap,
    agentBusy,
    agentEventsMap,
    agents,
  ]);

  const agentExecutionSummaryMap = useMemo(
    () =>
      Object.fromEntries(
        agentExecutionSnapshots.map((snapshot) => [snapshot.agentId, snapshot]),
      ),
    [agentExecutionSnapshots],
  );

  const executionStatusCounts = useMemo(
    () =>
      agentExecutionSnapshots.reduce(
        (acc, snapshot) => {
          acc.total += 1;
          acc[snapshot.status] += 1;
          return acc;
        },
        { total: 0, busy: 0, active: 0, idle: 0 },
      ),
    [agentExecutionSnapshots],
  );

  useEffect(() => {
    const currentActivity: Record<string, boolean> = {};

    (agents ?? []).forEach((agent) => {
      currentActivity[agent.id] =
        !!agentEventsMap[agent.id] || !!agentEventsMap[agent.roleName];
    });

    (agents ?? []).forEach((agent) => {
      const wasActive = previousActivityRef.current[agent.id];
      const isActive = currentActivity[agent.id];

      if (wasActive && !isActive && agent.reportsTo) {
        const pulseId = `${agent.id}-report-${Date.now()}`;
        const targetId = agent.reportsTo;
        setReportingPulses((previous) => [
          ...previous,
          { from: agent.id, to: targetId, id: pulseId },
        ]);

        window.setTimeout(() => {
          setReceivingState((previous) => ({ ...previous, [targetId]: true }));
          window.setTimeout(() => {
            setReceivingState((previous) => ({ ...previous, [targetId]: false }));
          }, 400);
        }, 1500);

        window.setTimeout(() => {
          setReportingPulses((previous) => previous.filter((pulse) => pulse.id !== pulseId));
        }, 1500);
      }

      if (!wasActive && isActive) {
        (agents ?? [])
          .filter((report) => report.reportsTo === agent.id)
          .forEach((report) => {
            const pulseId = `${agent.id}-cmd-${report.id}-${Date.now()}`;
            setCommandPulses((previous) => [
              ...previous,
              { from: agent.id, to: report.id, id: pulseId },
            ]);

            window.setTimeout(() => {
              setReceivingState((previous) => ({ ...previous, [report.id]: true }));
              window.setTimeout(() => {
                setReceivingState((previous) => ({ ...previous, [report.id]: false }));
              }, 400);
            }, 1000);

            window.setTimeout(() => {
              setCommandPulses((previous) => previous.filter((pulse) => pulse.id !== pulseId));
            }, 1000);
          });
      }
    });

    previousActivityRef.current = currentActivity;
  }, [agentEventsMap, agents]);

  const branchColorMap = useMemo(() => {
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
  }, [agents]);

  return {
    activityNowMs,
    agentEventsMap,
    agentExecutionSnapshots,
    agentExecutionSummaryMap,
    agentProgressMap,
    branchColorMap,
    commandPulses,
    executionStatusCounts,
    receivingState,
    reportingPulses,
  };
}
