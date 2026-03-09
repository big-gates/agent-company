import { TASK_LIST_INITIAL_VISIBLE_COUNT } from "@/app/composition/dashboard/advanced-controls/dashboard-defaults";
import {
  sortWorkTasksByLatest,
  summarizeActiveTask,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-presentation";
import type {
  RuntimeSnapshot,
  WorkTask,
} from "@/features/runtime-control/model/runtime-types";
import { isCompletedTaskStatus } from "@/features/runtime-control/model/runtime-stage";

export function buildSortedWorkTasks(runtimeSnapshot: RuntimeSnapshot | undefined): WorkTask[] {
  return sortWorkTasksByLatest(runtimeSnapshot?.tasks ?? [], runtimeSnapshot?.events ?? []);
}

export function buildCompletedWorkTasks(workTasks: WorkTask[]) {
  return workTasks.filter((task) => isCompletedTaskStatus(task.status));
}

export function buildVisibleWorkTasks(workTasks: WorkTask[], isTaskListExpanded: boolean) {
  return isTaskListExpanded
    ? workTasks
    : workTasks.slice(0, TASK_LIST_INITIAL_VISIBLE_COUNT);
}

export function buildUnreadReportCount(
  completedWorkTasks: WorkTask[],
  currentSeenReportWorkIds: string[],
) {
  const seenSet = new Set(currentSeenReportWorkIds);

  return completedWorkTasks.reduce((count, task) => {
    return seenSet.has(task.workId) ? count : count + 1;
  }, 0);
}

export function buildActiveExecutionMessage(runtimeSnapshot: RuntimeSnapshot | undefined) {
  if (!runtimeSnapshot) {
    return "";
  }

  const summary = summarizeActiveTask(runtimeSnapshot);
  if (!summary) {
    return "";
  }

  return `실행 중: ${summary.workId} (${summary.status})${summary.title ? ` - ${summary.title}` : ""}`;
}

export function hasMoreThanInitialVisibleTasks(workTasks: WorkTask[]) {
  return workTasks.length > TASK_LIST_INITIAL_VISIBLE_COUNT;
}

export function countHiddenWorkTasks(workTasks: WorkTask[]) {
  return Math.max(0, workTasks.length - TASK_LIST_INITIAL_VISIBLE_COUNT);
}
