import { useEffect, useState } from "react";

import type { ExecutionStage } from "@/features/runtime-control/model/runtime-stage";

export function useDashboardFocusedStage(currentStage: ExecutionStage | null) {
  const [focusedStage, setFocusedStage] = useState<ExecutionStage>("PLAN");

  useEffect(() => {
    if (currentStage) {
      setFocusedStage(currentStage);
    }
  }, [currentStage]);

  return {
    focusedStage,
    setFocusedStage,
  };
}
