import { useEffect, useMemo, useState } from "react";

import { TASK_LIST_INITIAL_VISIBLE_COUNT } from "@/app/composition/dashboard/dashboard-defaults";
import {
  sortWorkTasksByLatest,
  summarizeActiveTask,
} from "@/app/composition/dashboard/dashboard-runtime-presentation";
import type {
  RuntimeSnapshot,
  WorkTask,
} from "@/features/runtime-control/model/runtime-types";
import { isCompletedTaskStatus } from "@/features/runtime-control/model/runtime-stage";

type UseDashboardWorkTasksParams = {
  runtimeSnapshot: RuntimeSnapshot | undefined;
  currentSeenReportWorkIds: string[];
};

export function useDashboardWorkTasks({
  runtimeSnapshot,
  currentSeenReportWorkIds,
}: UseDashboardWorkTasksParams) {
  const [isTaskListExpanded, setIsTaskListExpanded] = useState(false);

  const workTasks: WorkTask[] = useMemo(
    () => sortWorkTasksByLatest(runtimeSnapshot?.tasks ?? [], runtimeSnapshot?.events ?? []),
    [runtimeSnapshot?.events, runtimeSnapshot?.tasks],
  );
  const completedWorkTasks = useMemo(
    () => workTasks.filter((task) => isCompletedTaskStatus(task.status)),
    [workTasks],
  );
  const hasMoreWorkTasks = workTasks.length > TASK_LIST_INITIAL_VISIBLE_COUNT;
  const hiddenWorkTaskCount = Math.max(0, workTasks.length - TASK_LIST_INITIAL_VISIBLE_COUNT);
  const visibleWorkTasks = useMemo(
    () =>
      isTaskListExpanded
        ? workTasks
        : workTasks.slice(0, TASK_LIST_INITIAL_VISIBLE_COUNT),
    [isTaskListExpanded, workTasks],
  );
  const completedTaskCount = completedWorkTasks.length;
  const inProgressTaskCount = workTasks.length - completedTaskCount;
  const unreadReportCount = useMemo(() => {
    const seenSet = new Set(currentSeenReportWorkIds);
    return completedWorkTasks.reduce((count, task) => {
      return seenSet.has(task.workId) ? count : count + 1;
    }, 0);
  }, [completedWorkTasks, currentSeenReportWorkIds]);

  useEffect(() => {
    if (!hasMoreWorkTasks && isTaskListExpanded) {
      setIsTaskListExpanded(false);
    }
  }, [hasMoreWorkTasks, isTaskListExpanded]);

  const activeExecutionMessage = useMemo(() => {
    if (!runtimeSnapshot) {
      return "";
    }

    const summary = summarizeActiveTask(runtimeSnapshot);
    if (!summary) {
      return "";
    }

    return `실행 중: ${summary.workId} (${summary.status})${summary.title ? ` - ${summary.title}` : ""}`;
  }, [runtimeSnapshot]);

  return {
    activeExecutionMessage,
    completedWorkTasks,
    completedTaskCount,
    hasMoreWorkTasks,
    hasUnreadReports: unreadReportCount > 0,
    hiddenWorkTaskCount,
    inProgressTaskCount,
    isTaskListExpanded,
    setIsTaskListExpanded,
    unreadReportCount,
    visibleWorkTasks,
    workTasks,
  };
}
