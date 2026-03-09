import type { RuntimeEvent } from "@/features/runtime-control/model/runtime-types";
import {
  isCompletedTaskStatus,
  normalizeExecutionStage,
  resolveStageFromTaskStatus,
} from "@/features/runtime-control/model/runtime-stage";
import type { RuntimeStageStateResolution } from "@/app/composition/dashboard/runtime/dashboard-runtime-stage-context-model";

function findLatestStageEvent(
  sortedEvents: RuntimeEvent[],
  activeWorkId: string,
) {
  const scopedEvents = activeWorkId
    ? sortedEvents.filter((event) => event.workId === activeWorkId)
    : sortedEvents;

  return scopedEvents.find((event) => normalizeExecutionStage(event.stage) !== null);
}

function isCycleEndStageEvent(latestStageEvent: RuntimeEvent | undefined) {
  const latestStageRaw =
    typeof latestStageEvent?.stage === "string"
      ? latestStageEvent.stage.trim().toUpperCase()
      : "";

  return latestStageRaw === "CYCLE_END";
}

export function resolveRuntimeStageState({
  activeWorkId,
  latestTaskStatus,
  resolvedActiveStatus,
  sortedEvents,
}: {
  activeWorkId: string;
  latestTaskStatus: string;
  resolvedActiveStatus: string;
  sortedEvents: RuntimeEvent[];
}): RuntimeStageStateResolution {
  const latestStageEvent = findLatestStageEvent(sortedEvents, activeWorkId);
  const currentStageFromEvent = latestStageEvent
    ? normalizeExecutionStage(latestStageEvent.stage)
    : null;

  return {
    currentStage:
      currentStageFromEvent ?? resolveStageFromTaskStatus(resolvedActiveStatus),
    isCycleCompleted:
      isCompletedTaskStatus(resolvedActiveStatus) ||
      isCompletedTaskStatus(latestTaskStatus) ||
      isCycleEndStageEvent(latestStageEvent),
    latestStageEvent,
  };
}

export function resolveRuntimeStageSummary(
  latestStageEvent: RuntimeEvent | undefined,
  isCycleCompleted: boolean,
) {
  return latestStageEvent?.message?.trim() ||
    (isCycleCompleted ? "CYCLE_END 승인까지 완료되었습니다." : "");
}
