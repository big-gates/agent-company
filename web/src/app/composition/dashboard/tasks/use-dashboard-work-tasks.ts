import { useEffect, useMemo, useState } from "react";

import {
  buildActiveExecutionMessage,
  buildCompletedWorkTasks,
  buildSortedWorkTasks,
  buildUnreadReportCount,
  buildVisibleWorkTasks,
  countHiddenWorkTasks,
  hasMoreThanInitialVisibleTasks,
} from "@/app/composition/dashboard/tasks/dashboard-work-task-helpers";
import type { RuntimeSnapshot, WorkTask } from "@/features/runtime-control/model/runtime-types";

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
    () => buildSortedWorkTasks(runtimeSnapshot),
    [runtimeSnapshot],
  );
  const completedWorkTasks = useMemo(
    () => buildCompletedWorkTasks(workTasks),
    [workTasks],
  );
  const hasMoreWorkTasks = hasMoreThanInitialVisibleTasks(workTasks);
  const hiddenWorkTaskCount = countHiddenWorkTasks(workTasks);
  const visibleWorkTasks = useMemo(
    () => buildVisibleWorkTasks(workTasks, isTaskListExpanded),
    [isTaskListExpanded, workTasks],
  );
  const completedTaskCount = completedWorkTasks.length;
  const inProgressTaskCount = workTasks.length - completedTaskCount;
  const unreadReportCount = useMemo(() => {
    return buildUnreadReportCount(completedWorkTasks, currentSeenReportWorkIds);
  }, [completedWorkTasks, currentSeenReportWorkIds]);

  useEffect(() => {
    if (!hasMoreWorkTasks && isTaskListExpanded) {
      setIsTaskListExpanded(false);
    }
  }, [hasMoreWorkTasks, isTaskListExpanded]);

  const activeExecutionMessage = useMemo(() => {
    return buildActiveExecutionMessage(runtimeSnapshot);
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
