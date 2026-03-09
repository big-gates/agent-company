import type { RuntimeEvent, RuntimeSnapshot, WorkTask } from "@/features/runtime-control/model/runtime-types";
import {
  isCompletedTaskStatus,
  normalizeExecutionStage,
  resolveStageFromTaskStatus,
  type ExecutionStage,
} from "@/features/runtime-control/model/runtime-stage";

export interface RuntimeActiveTaskState {
  activeStatus: string;
  activeTitle: string;
  activeWorkId: string;
}

export interface RuntimeStageStateResolution {
  currentStage: ExecutionStage | null;
  isCycleCompleted: boolean;
  latestStageEvent: RuntimeEvent | undefined;
}

function toRecord(value: unknown): Record<string, unknown> | null {
  if (!value || typeof value !== "object") {
    return null;
  }

  return value as Record<string, unknown>;
}

export function sortRuntimeEventsByLatest(events: RuntimeEvent[]) {
  return [...events].sort(
    (a, b) =>
      Date.parse(b.timestamp || "1970-01-01T00:00:00Z") -
      Date.parse(a.timestamp || "1970-01-01T00:00:00Z"),
  );
}

export function readRuntimeActiveTaskState(
  runtimeSnapshot: RuntimeSnapshot,
): RuntimeActiveTaskState {
  const liveState = toRecord(runtimeSnapshot.liveState);
  const activeTask = toRecord(liveState?.activeTask);

  return {
    activeWorkId:
      typeof activeTask?.workId === "string" ? activeTask.workId.trim() : "",
    activeTitle:
      typeof activeTask?.title === "string" ? activeTask.title.trim() : "",
    activeStatus:
      typeof activeTask?.status === "string" ? activeTask.status.trim() : "",
  };
}

export function resolveRuntimeActiveStatus({
  activeStatus,
  activeWorkId,
  sortedTasksByLatest,
  taskStatusByWorkId,
}: {
  activeStatus: string;
  activeWorkId: string;
  sortedTasksByLatest: WorkTask[];
  taskStatusByWorkId: Map<string, string>;
}) {
  const latestTaskStatus = sortedTasksByLatest[0]?.status?.trim() ?? "";

  return {
    latestTaskStatus,
    resolvedActiveStatus: activeWorkId
      ? taskStatusByWorkId.get(activeWorkId)?.trim() || activeStatus
      : activeStatus || latestTaskStatus,
  };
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
  const scopedEvents = activeWorkId
    ? sortedEvents.filter((event) => event.workId === activeWorkId)
    : sortedEvents;
  const latestStageEvent = scopedEvents.find(
    (event) => normalizeExecutionStage(event.stage) !== null,
  );
  const currentStageFromEvent = latestStageEvent
    ? normalizeExecutionStage(latestStageEvent.stage)
    : null;
  const latestStageRaw =
    typeof latestStageEvent?.stage === "string"
      ? latestStageEvent.stage.trim().toUpperCase()
      : "";

  return {
    currentStage:
      currentStageFromEvent ?? resolveStageFromTaskStatus(resolvedActiveStatus),
    isCycleCompleted:
      isCompletedTaskStatus(resolvedActiveStatus) ||
      isCompletedTaskStatus(latestTaskStatus) ||
      latestStageRaw === "CYCLE_END",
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
