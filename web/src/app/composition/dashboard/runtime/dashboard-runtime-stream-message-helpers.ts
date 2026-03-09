import { type QueryClient } from "@tanstack/react-query";
import { type Dispatch, type SetStateAction } from "react";

import { ACTIVITY_HISTORY_LIMIT } from "@/app/composition/dashboard/advanced-controls/dashboard-defaults";
import { toAgentActivityEvent } from "@/app/composition/dashboard/runtime/dashboard-runtime-activity-helpers";
import {
  parseRuntimeProgressUpdate,
  resolveSelectedChiefGroupId,
  shouldIncrementReportRefetchKey,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-activity-orchestration";
import type {
  RuntimeEvent,
  RuntimeSocketMessage,
} from "@/features/runtime-control/model/runtime-types";
import { queryKeys } from "@/shared/api/query-keys";

export interface DashboardRuntimeStreamMessageContext {
  incrementReportRefetchKey: () => void;
  normalizedWorkdir: string;
  queryClient: QueryClient;
  setAgentActivityHistoryMap: Dispatch<SetStateAction<Record<string, RuntimeEvent[]>>>;
  setAgentActivityMap: Dispatch<SetStateAction<Record<string, RuntimeEvent>>>;
  setAgentProgressMap: Dispatch<SetStateAction<Record<string, number>>>;
  setDirectiveMessage: (message: string) => void;
  setSelectedChiefGroupId: Dispatch<SetStateAction<string>>;
}

function handleRuntimeSnapshotMessage(
  parsed: RuntimeSocketMessage,
  queryClient: QueryClient,
) {
  if (parsed.type !== "runtime:snapshot" || !parsed.payload.workdir) {
    return false;
  }

  queryClient.setQueryData(queryKeys.runtime.status(parsed.payload.workdir), parsed.payload);
  return true;
}

function handleRuntimeOrgChartMessage(
  parsed: RuntimeSocketMessage,
  {
    queryClient,
    setSelectedChiefGroupId,
  }: Pick<
    DashboardRuntimeStreamMessageContext,
    "queryClient" | "setSelectedChiefGroupId"
  >,
) {
  if (parsed.type !== "runtime:org_chart") {
    return false;
  }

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
  return true;
}

function handleRuntimeAgentStreamMessage(
  parsed: RuntimeSocketMessage,
  {
    setAgentActivityHistoryMap,
    setAgentActivityMap,
  }: Pick<
    DashboardRuntimeStreamMessageContext,
    "setAgentActivityHistoryMap" | "setAgentActivityMap"
  >,
) {
  if (parsed.type !== "runtime:agent_stream") {
    return false;
  }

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
  return true;
}

function handleRuntimeScalingMessage(
  parsed: RuntimeSocketMessage,
  { normalizedWorkdir, queryClient }: Pick<
    DashboardRuntimeStreamMessageContext,
    "normalizedWorkdir" | "queryClient"
  >,
) {
  if (parsed.type !== "runtime:scaling" || parsed.payload.workdir !== normalizedWorkdir) {
    return false;
  }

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
  return true;
}

function handleRuntimeDirectiveMessage(
  parsed: RuntimeSocketMessage,
  {
    normalizedWorkdir,
    setDirectiveMessage,
  }: Pick<DashboardRuntimeStreamMessageContext, "normalizedWorkdir" | "setDirectiveMessage">,
) {
  if (parsed.type !== "runtime:directive" || parsed.payload.workdir !== normalizedWorkdir) {
    return false;
  }

  setDirectiveMessage(`[${parsed.payload.status}] ${parsed.payload.message}`);
  return true;
}

function handleRuntimeLogMessage(
  parsed: RuntimeSocketMessage,
  {
    incrementReportRefetchKey,
    normalizedWorkdir,
    setAgentProgressMap,
  }: Pick<
    DashboardRuntimeStreamMessageContext,
    "incrementReportRefetchKey" | "normalizedWorkdir" | "setAgentProgressMap"
  >,
) {
  if (parsed.type !== "runtime:log") {
    return false;
  }

  if (shouldIncrementReportRefetchKey(parsed, normalizedWorkdir)) {
    incrementReportRefetchKey();
  }

  const progressUpdate = parseRuntimeProgressUpdate(parsed, normalizedWorkdir);
  if (progressUpdate) {
    setAgentProgressMap((previous) => ({
      ...previous,
      [progressUpdate.workId]: progressUpdate.pct,
    }));
  }

  return true;
}

export function handleDashboardRuntimeParsedSocketMessage(
  parsed: RuntimeSocketMessage,
  context: DashboardRuntimeStreamMessageContext,
) {
  return (
    handleRuntimeSnapshotMessage(parsed, context.queryClient) ||
    handleRuntimeOrgChartMessage(parsed, context) ||
    handleRuntimeAgentStreamMessage(parsed, context) ||
    handleRuntimeScalingMessage(parsed, context) ||
    handleRuntimeDirectiveMessage(parsed, context) ||
    handleRuntimeLogMessage(parsed, context)
  );
}
