import { type QueryClient } from "@tanstack/react-query";
import { type Dispatch, type SetStateAction } from "react";

import { ACTIVITY_HISTORY_LIMIT } from "@/app/composition/dashboard/advanced-controls/dashboard-defaults";
import {
  isRuntimeSocketMessage,
  toAgentActivityEvent,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-activity-helpers";
import {
  parseRuntimeProgressUpdate,
  resolveSelectedChiefGroupId,
  shouldIncrementReportRefetchKey,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-activity-orchestration";
import type { Pulse } from "@/app/composition/dashboard/runtime/dashboard-runtime-activity-types";
import type {
  RuntimeEvent,
  RuntimeSocketMessage,
} from "@/features/runtime-control/model/runtime-types";
import { queryKeys } from "@/shared/api/query-keys";

interface DashboardRuntimeStreamStateSetters {
  resetPreviousActivity: () => void;
  setAgentActivityHistoryMap: Dispatch<SetStateAction<Record<string, RuntimeEvent[]>>>;
  setAgentActivityMap: Dispatch<SetStateAction<Record<string, RuntimeEvent>>>;
  setAgentProgressMap: Dispatch<SetStateAction<Record<string, number>>>;
  setCommandPulses: Dispatch<SetStateAction<Pulse[]>>;
  setReceivingState: Dispatch<SetStateAction<Record<string, boolean>>>;
  setReportingPulses: Dispatch<SetStateAction<Pulse[]>>;
}

interface DashboardRuntimeSocketMessageHandlerParams {
  incrementReportRefetchKey: () => void;
  normalizedWorkdir: string;
  queryClient: QueryClient;
  rawData: string;
  setAgentActivityHistoryMap: Dispatch<SetStateAction<Record<string, RuntimeEvent[]>>>;
  setAgentActivityMap: Dispatch<SetStateAction<Record<string, RuntimeEvent>>>;
  setAgentProgressMap: Dispatch<SetStateAction<Record<string, number>>>;
  setDirectiveMessage: (message: string) => void;
  setSelectedChiefGroupId: Dispatch<SetStateAction<string>>;
}

export function resetDashboardRuntimeStreamState({
  resetPreviousActivity,
  setAgentActivityHistoryMap,
  setAgentActivityMap,
  setAgentProgressMap,
  setCommandPulses,
  setReceivingState,
  setReportingPulses,
}: DashboardRuntimeStreamStateSetters) {
  setAgentActivityMap({});
  setAgentActivityHistoryMap({});
  setReportingPulses([]);
  setCommandPulses([]);
  setReceivingState({});
  setAgentProgressMap({});
  resetPreviousActivity();
}

export function handleDashboardRuntimeSocketMessage({
  incrementReportRefetchKey,
  normalizedWorkdir,
  queryClient,
  rawData,
  setAgentActivityHistoryMap,
  setAgentActivityMap,
  setAgentProgressMap,
  setDirectiveMessage,
  setSelectedChiefGroupId,
}: DashboardRuntimeSocketMessageHandlerParams) {
  const parsed = parseDashboardRuntimeSocketMessage(rawData);
  if (!parsed) {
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
        [parsed.payload.agent]: [activityEvent, ...history].slice(0, ACTIVITY_HISTORY_LIMIT),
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
}

function parseDashboardRuntimeSocketMessage(rawData: string): RuntimeSocketMessage | null {
  try {
    const parsed = JSON.parse(rawData) as unknown;
    return isRuntimeSocketMessage(parsed) ? parsed : null;
  } catch {
    return null;
  }
}
