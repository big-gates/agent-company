import { type QueryClient } from "@tanstack/react-query";
import { type Dispatch, type SetStateAction } from "react";

import type { Pulse } from "@/app/composition/dashboard/runtime/dashboard-runtime-activity-types";
import type { RuntimeEvent } from "@/features/runtime-control/model/runtime-types";

export interface DashboardRuntimeStreamParams {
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
