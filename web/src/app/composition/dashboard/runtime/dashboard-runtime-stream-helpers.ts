import { type Dispatch, type SetStateAction } from "react";

import type { Pulse } from "@/app/composition/dashboard/runtime/dashboard-runtime-activity-types";
import {
  handleDashboardRuntimeParsedSocketMessage,
  type DashboardRuntimeStreamMessageContext,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-stream-message-helpers";
import { isRuntimeSocketMessage } from "@/app/composition/dashboard/runtime/dashboard-runtime-activity-helpers";
import type {
  RuntimeEvent,
  RuntimeSocketMessage,
} from "@/features/runtime-control/model/runtime-types";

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
  rawData: string;
  streamContext: DashboardRuntimeStreamMessageContext;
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
  rawData,
  streamContext,
}: DashboardRuntimeSocketMessageHandlerParams) {
  const parsed = parseDashboardRuntimeSocketMessage(rawData);
  if (!parsed) {
    return;
  }
  handleDashboardRuntimeParsedSocketMessage(parsed, streamContext);
}

function parseDashboardRuntimeSocketMessage(rawData: string): RuntimeSocketMessage | null {
  try {
    const parsed = JSON.parse(rawData) as unknown;
    return isRuntimeSocketMessage(parsed) ? parsed : null;
  } catch {
    return null;
  }
}
