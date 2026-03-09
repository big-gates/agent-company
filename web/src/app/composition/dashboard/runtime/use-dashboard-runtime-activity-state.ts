import { type Dispatch, type MutableRefObject, type SetStateAction, useEffect, useRef, useState } from "react";

import type { Pulse } from "@/app/composition/dashboard/runtime/dashboard-runtime-activity-types";
import type { RuntimeEvent } from "@/features/runtime-control/model/runtime-types";

export function useDashboardRuntimeActivityState() {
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

  return {
    activityNowMs,
    agentActivityHistoryMap,
    agentActivityMap,
    agentProgressMap,
    commandPulses,
    previousActivityRef,
    receivingState,
    reportingPulses,
    setAgentActivityHistoryMap,
    setAgentActivityMap,
    setAgentProgressMap,
    setCommandPulses,
    setReceivingState,
    setReportingPulses,
  };
}

export type DashboardRuntimeActivityState = ReturnType<typeof useDashboardRuntimeActivityState>;
export type DashboardRuntimeActivityStateSetter<T> = Dispatch<SetStateAction<T>>;
export type DashboardRuntimeActivityPreviousRef = MutableRefObject<Record<string, boolean>>;
