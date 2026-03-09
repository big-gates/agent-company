import { type Dispatch, type MutableRefObject, type SetStateAction, useEffect } from "react";

import {
  appendDashboardPulse,
  buildDashboardPulseId,
  scheduleDashboardPulseCleanup,
  scheduleDashboardReceivingFlash,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-pulse-helpers";
import {
  buildCurrentActivityMap,
  resolveNewlyActivatedCommandTargets,
  resolveNewlyReportingAgents,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-activity-orchestration";
import type { Pulse } from "@/app/composition/dashboard/runtime/dashboard-runtime-activity-types";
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
        const pulseId = buildDashboardPulseId(agent.id, "report");
        const targetId = agent.reportsTo!;
        appendDashboardPulse({
          pulse: { from: agent.id, to: targetId, id: pulseId },
          setPulses: setReportingPulses,
        });
        scheduleDashboardReceivingFlash({
          setReceivingState,
          targetId,
          triggerDelayMs: 1500,
        });
        scheduleDashboardPulseCleanup({
          pulseId,
          setPulses: setReportingPulses,
          ttlMs: 1500,
        });
      },
    );

    resolveNewlyActivatedCommandTargets(agents, currentActivity, previousActivityRef.current).forEach(
      ({ from, to }) => {
        const pulseId = buildDashboardPulseId(from, "cmd", to);
        appendDashboardPulse({
          pulse: { from, to, id: pulseId },
          setPulses: setCommandPulses,
        });
        scheduleDashboardReceivingFlash({
          setReceivingState,
          targetId: to,
          triggerDelayMs: 1000,
        });
        scheduleDashboardPulseCleanup({
          pulseId,
          setPulses: setCommandPulses,
          ttlMs: 1000,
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
