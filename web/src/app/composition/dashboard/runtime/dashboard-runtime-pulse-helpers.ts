import { type Dispatch, type SetStateAction } from "react";

import type { Pulse } from "@/app/composition/dashboard/runtime/dashboard-runtime-activity-types";

const DASHBOARD_RECEIVING_FLASH_MS = 400;

export function buildDashboardPulseId(...parts: string[]) {
  return `${parts.join("-")}-${Date.now()}`;
}

export function appendDashboardPulse({
  pulse,
  setPulses,
}: {
  pulse: Pulse;
  setPulses: Dispatch<SetStateAction<Pulse[]>>;
}) {
  setPulses((previous) => [...previous, pulse]);
}

export function scheduleDashboardPulseCleanup({
  pulseId,
  setPulses,
  ttlMs,
}: {
  pulseId: string;
  setPulses: Dispatch<SetStateAction<Pulse[]>>;
  ttlMs: number;
}) {
  window.setTimeout(() => {
    setPulses((previous) => previous.filter((pulse) => pulse.id !== pulseId));
  }, ttlMs);
}

export function scheduleDashboardReceivingFlash({
  setReceivingState,
  targetId,
  triggerDelayMs,
}: {
  setReceivingState: Dispatch<SetStateAction<Record<string, boolean>>>;
  targetId: string;
  triggerDelayMs: number;
}) {
  window.setTimeout(() => {
    setReceivingState((previous) => ({ ...previous, [targetId]: true }));
    window.setTimeout(() => {
      setReceivingState((previous) => ({ ...previous, [targetId]: false }));
    }, DASHBOARD_RECEIVING_FLASH_MS);
  }, triggerDelayMs);
}
