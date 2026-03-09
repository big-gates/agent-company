import { type Dispatch, type MutableRefObject, type SetStateAction, useEffect } from "react";

import {
  buildCurrentActivityMap,
  resolveNewlyActivatedCommandTargets,
  resolveNewlyReportingAgents,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-activity-orchestration";
import type { Pulse } from "@/app/composition/dashboard/runtime/dashboard-runtime-activity-types";
import {
  dispatchDashboardCommandPulse,
  dispatchDashboardReportingPulse,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-pulse-dispatch-helpers";
import type { Agent } from "@/features/agent-management/model/types";
import type { RuntimeEvent } from "@/features/runtime-control/model/runtime-types";

interface UseDashboardRuntimePulsesParams {
  agentEventsMap: Record<string, RuntimeEvent>;
  agents: Agent[] | undefined;
  previousActivityRef: MutableRefObject<Record<string, boolean>>;
  setCommandPulses: Dispatch<SetStateAction<Pulse[]>>;
  setReceivingState: Dispatch<SetStateAction<Record<string, boolean>>>;
  setReportingPulses: Dispatch<SetStateAction<Pulse[]>>;
}

export function useDashboardRuntimePulses({
  agentEventsMap,
  agents,
  previousActivityRef,
  setCommandPulses,
  setReceivingState,
  setReportingPulses,
}: UseDashboardRuntimePulsesParams) {
  useEffect(() => {
    const currentActivity = buildCurrentActivityMap(agents, agentEventsMap);

    resolveNewlyReportingAgents(agents, currentActivity, previousActivityRef.current).forEach(
      (agent) => {
        dispatchDashboardReportingPulse({
          agent,
          setReceivingState,
          setReportingPulses,
        });
      },
    );

    resolveNewlyActivatedCommandTargets(agents, currentActivity, previousActivityRef.current).forEach(
      ({ from, to }) => {
        dispatchDashboardCommandPulse({
          from,
          setCommandPulses,
          setReceivingState,
          to,
        });
      },
    );

    previousActivityRef.current = currentActivity;
  }, [
    agentEventsMap,
    agents,
    previousActivityRef,
    setCommandPulses,
    setReceivingState,
    setReportingPulses,
  ]);
}
