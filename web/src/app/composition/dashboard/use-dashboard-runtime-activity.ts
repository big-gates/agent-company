import { type QueryClient } from "@tanstack/react-query";
import { type Dispatch, type SetStateAction, useEffect, useMemo, useRef, useState } from "react";

import { ACTIVITY_HISTORY_LIMIT } from "@/app/composition/dashboard/dashboard-defaults";
import {
  buildAgentExecutionSnapshots,
  buildBranchColorMap,
  buildExecutionStatusCounts,
  isRuntimeSocketMessage,
  toAgentActivityEvent,
  type AgentExecutionSnapshot,
} from "@/app/composition/dashboard/dashboard-runtime-activity-helpers";
import {
  buildCurrentActivityMap,
  buildRuntimeSubscriptionMessage,
  parseRuntimeProgressUpdate,
  resolveNewlyActivatedCommandTargets,
  resolveNewlyReportingAgents,
  resolveSelectedChiefGroupId,
  shouldIncrementReportRefetchKey,
} from "@/app/composition/dashboard/dashboard-runtime-activity-orchestration";
import { getRuntimeWebSocketUrl } from "@/features/runtime-control/api/runtime-api";
import type {
  RuntimeEvent,
} from "@/features/runtime-control/model/runtime-types";
import type { Agent } from "@/features/agent-management/model/types";
import { queryKeys } from "@/shared/api/query-keys";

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
      socket.send(buildRuntimeSubscriptionMessage(normalizedWorkdir));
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
          setSelectedChiefGroupId((previous) =>
            resolveSelectedChiefGroupId(parsed.payload.groups, previous),
          );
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
          shouldIncrementReportRefetchKey(parsed, normalizedWorkdir)
        ) {
          incrementReportRefetchKey();
        }

        if (parsed.type === "runtime:log") {
          const progressUpdate = parseRuntimeProgressUpdate(parsed, normalizedWorkdir);
          if (progressUpdate) {
            setAgentProgressMap((previous) => ({
              ...previous,
              [progressUpdate.workId]: progressUpdate.pct,
            }));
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
    return buildAgentExecutionSnapshots({
      activityNowMs,
      agentActivityHistoryMap,
      agentBusy,
      agentEventsMap,
      agents,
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
    () => buildExecutionStatusCounts(agentExecutionSnapshots),
    [agentExecutionSnapshots],
  );

  useEffect(() => {
    const currentActivity = buildCurrentActivityMap(agents, agentEventsMap);

    resolveNewlyReportingAgents(
      agents,
      currentActivity,
      previousActivityRef.current,
    ).forEach((agent) => {
      const pulseId = `${agent.id}-report-${Date.now()}`;
      const targetId = agent.reportsTo!;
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
    });

    resolveNewlyActivatedCommandTargets(
      agents,
      currentActivity,
      previousActivityRef.current,
    ).forEach(({ from, to }) => {
      const pulseId = `${from}-cmd-${to}-${Date.now()}`;
      setCommandPulses((previous) => [
        ...previous,
        { from, to, id: pulseId },
      ]);

      window.setTimeout(() => {
        setReceivingState((previous) => ({ ...previous, [to]: true }));
        window.setTimeout(() => {
          setReceivingState((previous) => ({ ...previous, [to]: false }));
        }, 400);
      }, 1000);

      window.setTimeout(() => {
        setCommandPulses((previous) => previous.filter((pulse) => pulse.id !== pulseId));
      }, 1000);
    });

    previousActivityRef.current = currentActivity;
  }, [agentEventsMap, agents]);

  const branchColorMap = useMemo(() => buildBranchColorMap(agents), [agents]);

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
