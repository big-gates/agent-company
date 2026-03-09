import type {
  RuntimeEvent,
  RuntimeSnapshot,
  WorkTask,
} from "@/features/runtime-control/model/runtime-types";
import type {
  RuntimeActiveStatusResolution,
  RuntimeActiveTaskState,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-stage-context-model";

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
}): RuntimeActiveStatusResolution {
  const latestTaskStatus = sortedTasksByLatest[0]?.status?.trim() ?? "";

  return {
    latestTaskStatus,
    resolvedActiveStatus: activeWorkId
      ? taskStatusByWorkId.get(activeWorkId)?.trim() || activeStatus
      : activeStatus || latestTaskStatus,
  };
}
