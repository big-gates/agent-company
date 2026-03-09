import type { RuntimeEvent } from "@/features/runtime-control/model/runtime-types";
import type { ExecutionStage } from "@/features/runtime-control/model/runtime-stage";

export interface RuntimeActiveTaskState {
  activeStatus: string;
  activeTitle: string;
  activeWorkId: string;
}

export interface RuntimeActiveStatusResolution {
  latestTaskStatus: string;
  resolvedActiveStatus: string;
}

export interface RuntimeStageStateResolution {
  currentStage: ExecutionStage | null;
  isCycleCompleted: boolean;
  latestStageEvent: RuntimeEvent | undefined;
}
