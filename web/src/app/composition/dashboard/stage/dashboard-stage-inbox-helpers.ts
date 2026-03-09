import {
  buildBlockedStageInboxItemFromStatus,
  buildStandardStageInboxItem,
} from "@/app/composition/dashboard/stage/dashboard-stage-inbox-builders";
import {
  type StageInboxItem,
  type StageInboxLevel,
} from "@/app/composition/dashboard/stage/dashboard-stage-workflow";
import type { RuntimeEvent, WorkTask } from "@/features/runtime-control/model/runtime-types";
import { normalizeExecutionStage } from "@/features/runtime-control/model/runtime-stage";

const INBOX_PRIORITY: Record<StageInboxLevel, number> = {
  critical: 0,
  attention: 1,
  info: 2,
};

export function buildTaskStatusByWorkId(tasks: WorkTask[]) {
  const taskStatusByWorkId = new Map<string, string>();
  for (const task of tasks) {
    const workId = task.workId?.trim();
    if (!workId || taskStatusByWorkId.has(workId)) {
      continue;
    }
    taskStatusByWorkId.set(workId, task.status ?? "");
  }
  return taskStatusByWorkId;
}

export function buildStageInbox(
  sortedEvents: RuntimeEvent[],
  taskStatusByWorkId: Map<string, string>,
): StageInboxItem[] {
  const latestByWork = new Map<string, RuntimeEvent>();
  for (const event of sortedEvents) {
    const workId = event.workId?.trim();
    if (!workId || workId === "-" || latestByWork.has(workId)) {
      continue;
    }
    latestByWork.set(workId, event);
  }

  const inbox: StageInboxItem[] = [];
  for (const [workId, event] of latestByWork) {
    const stageUpper = (event.stage || "").toUpperCase();

    if (stageUpper === "BLOCKED") {
      const blockedItem = buildBlockedStageInboxItemFromStatus(
        event,
        workId,
        taskStatusByWorkId.get(workId) ?? "",
      );
      if (blockedItem) {
        inbox.push(blockedItem);
      }
      continue;
    }

    const normalizedStage = normalizeExecutionStage(event.stage);

    if (normalizedStage === "PLAN") {
      inbox.push(buildStandardStageInboxItem("PLAN", event, workId));
      continue;
    }

    if (normalizedStage === "WORK") {
      inbox.push(buildStandardStageInboxItem("WORK", event, workId));
      continue;
    }

    if (normalizedStage === "REVIEW") {
      inbox.push(buildStandardStageInboxItem("REVIEW", event, workId));
    }
  }

  inbox.sort((a, b) => {
    const priorityDiff = INBOX_PRIORITY[a.level] - INBOX_PRIORITY[b.level];
    if (priorityDiff !== 0) {
      return priorityDiff;
    }

    return (
      Date.parse(b.updatedAt || "1970-01-01T00:00:00Z") -
      Date.parse(a.updatedAt || "1970-01-01T00:00:00Z")
    );
  });

  return inbox.slice(0, 6);
}
