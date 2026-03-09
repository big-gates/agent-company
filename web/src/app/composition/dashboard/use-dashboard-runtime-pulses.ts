import { type Dispatch, type MutableRefObject, type SetStateAction, useEffect } from "react";

import {
  buildCurrentActivityMap,
  resolveNewlyActivatedCommandTargets,
  resolveNewlyReportingAgents,
} from "@/app/composition/dashboard/dashboard-runtime-activity-orchestration";
import type { Pulse } from "@/app/composition/dashboard/dashboard-runtime-activity-types";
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
        const pulseId = `${agent.id}-report-${Date.now()}`;
        const targetId = agent.reportsTo!;
        setReportingPulses((previous) => [...previous, { from: agent.id, to: targetId, id: pulseId }]);

        window.setTimeout(() => {
          setReceivingState((previous) => ({ ...previous, [targetId]: true }));
          window.setTimeout(() => {
            setReceivingState((previous) => ({ ...previous, [targetId]: false }));
          }, 400);
        }, 1500);

        window.setTimeout(() => {
          setReportingPulses((previous) => previous.filter((pulse) => pulse.id !== pulseId));
        }, 1500);
      },
    );

    resolveNewlyActivatedCommandTargets(agents, currentActivity, previousActivityRef.current).forEach(
      ({ from, to }) => {
        const pulseId = `${from}-cmd-${to}-${Date.now()}`;
        setCommandPulses((previous) => [...previous, { from, to, id: pulseId }]);

        window.setTimeout(() => {
          setReceivingState((previous) => ({ ...previous, [to]: true }));
          window.setTimeout(() => {
            setReceivingState((previous) => ({ ...previous, [to]: false }));
          }, 400);
        }, 1000);

        window.setTimeout(() => {
          setCommandPulses((previous) => previous.filter((pulse) => pulse.id !== pulseId));
        }, 1000);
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
