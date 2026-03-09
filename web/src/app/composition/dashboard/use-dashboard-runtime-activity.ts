import { type QueryClient } from "@tanstack/react-query";
import { type Dispatch, type SetStateAction, useEffect, useMemo, useRef, useState } from "react";

import {
  buildAgentExecutionSnapshots,
  buildBranchColorMap,
  buildExecutionStatusCounts,
  type AgentExecutionSnapshot,
} from "@/app/composition/dashboard/dashboard-runtime-activity-helpers";
import type { Pulse } from "@/app/composition/dashboard/dashboard-runtime-activity-types";
import { useDashboardRuntimePulses } from "@/app/composition/dashboard/use-dashboard-runtime-pulses";
import { useDashboardRuntimeStream } from "@/app/composition/dashboard/use-dashboard-runtime-stream";
import type { Agent } from "@/features/agent-management/model/types";
import type { RuntimeEvent } from "@/features/runtime-control/model/runtime-types";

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

  useDashboardRuntimeStream({
    incrementReportRefetchKey,
    normalizedWorkdir,
    queryClient,
    resetPreviousActivity: () => {
      previousActivityRef.current = {};
    },
    setAgentActivityHistoryMap,
    setAgentActivityMap,
    setAgentProgressMap,
    setCommandPulses,
    setDirectiveMessage,
    setReceivingState,
    setReportingPulses,
    setSelectedChiefGroupId,
  });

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

  useDashboardRuntimePulses({
    agentEventsMap,
    agents,
    previousActivityRef,
    setCommandPulses,
    setReceivingState,
    setReportingPulses,
  });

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
