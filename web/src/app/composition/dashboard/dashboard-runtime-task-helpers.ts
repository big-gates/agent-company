import type {
  RuntimeEvent,
  RuntimeSnapshot,
  WorkTask,
} from "@/features/runtime-control/model/runtime-types";

export function summarizeActiveTask(snapshot: RuntimeSnapshot) {
  const liveState = snapshot.liveState;
  if (!liveState || typeof liveState !== "object") {
    return null;
  }

  const activeTask = (liveState as Record<string, unknown>).activeTask;
  if (!activeTask || typeof activeTask !== "object") {
    return null;
  }

  const workId = (activeTask as Record<string, unknown>).workId;
  const status = (activeTask as Record<string, unknown>).status;
  const title = (activeTask as Record<string, unknown>).title;
  if (typeof workId !== "string" || !workId.trim()) {
    return null;
  }

  return {
    workId: workId.trim(),
    status: typeof status === "string" && status.trim() ? status.trim() : "unknown",
    title: typeof title === "string" && title.trim() ? title.trim() : "",
  };
}

function parseWorkIdTimestampMs(workId: string): number {
  const pattern = /(\d{8})-(\d{9})/g;
  const matches = [...workId.matchAll(pattern)];
  const latest = matches.at(-1);
  if (!latest) {
    return Number.NEGATIVE_INFINITY;
  }

  const datePart = latest[1];
  const timePart = latest[2];
  const iso = `${datePart.slice(0, 4)}-${datePart.slice(4, 6)}-${datePart.slice(6, 8)}T${timePart.slice(0, 2)}:${timePart.slice(2, 4)}:${timePart.slice(4, 6)}.${timePart.slice(6, 9)}Z`;
  const parsed = Date.parse(iso);
  return Number.isFinite(parsed) ? parsed : Number.NEGATIVE_INFINITY;
}

export function sortWorkTasksByLatest(
  tasks: WorkTask[],
  events: RuntimeEvent[],
): WorkTask[] {
  if (tasks.length <= 1) {
    return tasks;
  }

  const latestEventTimestampByWorkId = new Map<string, number>();
  for (const event of events) {
    const workId = event.workId?.trim();
    if (!workId || workId === "-") {
      continue;
    }

    const parsedTimestamp = Date.parse(event.timestamp || "");
    if (!Number.isFinite(parsedTimestamp)) {
      continue;
    }

    const previous = latestEventTimestampByWorkId.get(workId);
    if (previous === undefined || parsedTimestamp > previous) {
      latestEventTimestampByWorkId.set(workId, parsedTimestamp);
    }
  }

  const originalIndex = new Map<string, number>();
  tasks.forEach((task, index) => {
    originalIndex.set(task.workId, index);
  });

  const resolveTaskTimestamp = (task: WorkTask) => {
    const normalizedWorkId = task.workId?.trim() ?? "";
    const fromEvent = latestEventTimestampByWorkId.get(normalizedWorkId);
    if (typeof fromEvent === "number") {
      return fromEvent;
    }
    return parseWorkIdTimestampMs(normalizedWorkId);
  };

  return [...tasks].sort((a, b) => {
    const timestampDiff = resolveTaskTimestamp(b) - resolveTaskTimestamp(a);
    if (timestampDiff !== 0) {
      return timestampDiff;
    }

    return (originalIndex.get(b.workId) ?? 0) - (originalIndex.get(a.workId) ?? 0);
  });
}
