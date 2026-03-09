import { type QueryClient } from "@tanstack/react-query";
import { type Dispatch, type SetStateAction, useEffect } from "react";

import { ACTIVITY_HISTORY_LIMIT } from "@/app/composition/dashboard/dashboard-defaults";
import {
  isRuntimeSocketMessage,
  toAgentActivityEvent,
} from "@/app/composition/dashboard/dashboard-runtime-activity-helpers";
import {
  buildRuntimeSubscriptionMessage,
  parseRuntimeProgressUpdate,
  resolveSelectedChiefGroupId,
  shouldIncrementReportRefetchKey,
} from "@/app/composition/dashboard/dashboard-runtime-activity-orchestration";
import type { Pulse } from "@/app/composition/dashboard/dashboard-runtime-activity-types";
import { getRuntimeWebSocketUrl } from "@/features/runtime-control/api/runtime-api";
import type { RuntimeEvent } from "@/features/runtime-control/model/runtime-types";
import { queryKeys } from "@/shared/api/query-keys";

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
    setAgentActivityMap({});
    setAgentActivityHistoryMap({});
    setReportingPulses([]);
    setCommandPulses([]);
    setReceivingState({});
    setAgentProgressMap({});
    resetPreviousActivity();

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
          queryClient.setQueryData(queryKeys.runtime.status(parsed.payload.workdir), parsed.payload);
          return;
        }

        if (parsed.type === "runtime:org_chart") {
          queryClient.setQueryData(queryKeys.runtime.orgChart(parsed.payload.workdir), parsed.payload);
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

        if (parsed.type === "runtime:scaling" && parsed.payload.workdir === normalizedWorkdir) {
          queryClient.setQueryData(
            queryKeys.runtime.scalingStatus(normalizedWorkdir, parsed.payload.chiefGroupId),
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

        if (parsed.type === "runtime:directive" && parsed.payload.workdir === normalizedWorkdir) {
          setDirectiveMessage(`[${parsed.payload.status}] ${parsed.payload.message}`);
        }

        if (parsed.type === "runtime:log" && shouldIncrementReportRefetchKey(parsed, normalizedWorkdir)) {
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
