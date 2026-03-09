import { type Dispatch, type SetStateAction } from "react";

import {
  appendDashboardPulse,
  buildDashboardPulseId,
  scheduleDashboardPulseCleanup,
  scheduleDashboardReceivingFlash,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-pulse-helpers";
import type { Pulse } from "@/app/composition/dashboard/runtime/dashboard-runtime-activity-types";
import type { Agent } from "@/features/agent-management/model/types";

export function dispatchDashboardReportingPulse({
  agent,
  setReceivingState,
  setReportingPulses,
}: {
  agent: Agent;
  setReceivingState: Dispatch<SetStateAction<Record<string, boolean>>>;
  setReportingPulses: Dispatch<SetStateAction<Pulse[]>>;
}) {
  const targetId = agent.reportsTo;
  if (!targetId) {
    return;
  }

  const pulseId = buildDashboardPulseId(agent.id, "report");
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
}

export function dispatchDashboardCommandPulse({
  from,
  setCommandPulses,
  setReceivingState,
  to,
}: {
  from: string;
  setCommandPulses: Dispatch<SetStateAction<Pulse[]>>;
  setReceivingState: Dispatch<SetStateAction<Record<string, boolean>>>;
  to: string;
}) {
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
}
