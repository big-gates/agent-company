import { type QueryClient } from "@tanstack/react-query";
import { type Dispatch, type SetStateAction, useEffect } from "react";

import { buildRuntimeSubscriptionMessage } from "@/app/composition/dashboard/runtime/dashboard-runtime-activity-orchestration";
import {
  handleDashboardRuntimeSocketMessage,
  resetDashboardRuntimeStreamState,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-stream-helpers";
import type { Pulse } from "@/app/composition/dashboard/runtime/dashboard-runtime-activity-types";
import { getRuntimeWebSocketUrl } from "@/features/runtime-control/api/runtime-api";
import type { RuntimeEvent } from "@/features/runtime-control/model/runtime-types";

interface UseDashboardRuntimeStreamParams {
  incrementReportRefetchKey: () => void;
  normalizedWorkdir: string;
  queryClient: QueryClient;
  resetPreviousActivity: () => void;
  setAgentActivityHistoryMap: Dispatch<SetStateAction<Record<string, RuntimeEvent[]>>>;
  setAgentActivityMap: Dispatch<SetStateAction<Record<string, RuntimeEvent>>>;
  setAgentProgressMap: Dispatch<SetStateAction<Record<string, number>>>;
  setCommandPulses: Dispatch<SetStateAction<Pulse[]>>;
  setDirectiveMessage: (message: string) => void;
  setReceivingState: Dispatch<SetStateAction<Record<string, boolean>>>;
  setReportingPulses: Dispatch<SetStateAction<Pulse[]>>;
  setSelectedChiefGroupId: Dispatch<SetStateAction<string>>;
}

export function useDashboardRuntimeStream({
  incrementReportRefetchKey,
  normalizedWorkdir,
  queryClient,
  resetPreviousActivity,
  setAgentActivityHistoryMap,
  setAgentActivityMap,
  setAgentProgressMap,
  setCommandPulses,
  setDirectiveMessage,
  setReceivingState,
  setReportingPulses,
  setSelectedChiefGroupId,
}: UseDashboardRuntimeStreamParams) {
  useEffect(() => {
    resetDashboardRuntimeStreamState({
      resetPreviousActivity,
      setAgentActivityHistoryMap,
      setAgentActivityMap,
      setAgentProgressMap,
      setCommandPulses,
      setReceivingState,
      setReportingPulses,
    });

    if (!normalizedWorkdir) {
      return;
    }

    const socket = new WebSocket(getRuntimeWebSocketUrl());

    socket.onopen = () => {
      socket.send(buildRuntimeSubscriptionMessage(normalizedWorkdir));
    };

    socket.onmessage = (event) => {
      handleDashboardRuntimeSocketMessage({
        rawData: String(event.data),
        streamContext: {
          incrementReportRefetchKey,
          normalizedWorkdir,
          queryClient,
          setAgentActivityHistoryMap,
          setAgentActivityMap,
          setAgentProgressMap,
          setDirectiveMessage,
          setSelectedChiefGroupId,
        },
      });
    };

    return () => {
      socket.close();
    };
  }, [
    incrementReportRefetchKey,
    normalizedWorkdir,
    queryClient,
    resetPreviousActivity,
    setAgentActivityHistoryMap,
    setAgentActivityMap,
    setAgentProgressMap,
    setCommandPulses,
    setDirectiveMessage,
    setReceivingState,
    setReportingPulses,
    setSelectedChiefGroupId,
  ]);
}
