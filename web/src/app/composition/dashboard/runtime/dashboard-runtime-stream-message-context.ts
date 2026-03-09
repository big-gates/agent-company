import { type QueryClient } from "@tanstack/react-query";
import { type Dispatch, type SetStateAction } from "react";

import type { RuntimeEvent } from "@/features/runtime-control/model/runtime-types";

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
