import { sortWorkTasksByLatest } from "@/app/composition/dashboard/runtime/dashboard-runtime-presentation";
import {
  readRuntimeActiveTaskState,
  resolveRuntimeActiveStatus,
  resolveRuntimeStageState,
  resolveRuntimeStageSummary,
  sortRuntimeEventsByLatest,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-stage-context-helpers";
import {
  buildStageInbox,
  buildTaskStatusByWorkId,
} from "@/app/composition/dashboard/stage/dashboard-stage-inbox-helpers";
import { type StageInboxItem } from "@/app/composition/dashboard/stage/dashboard-stage-workflow";
import type { RuntimeSnapshot } from "@/features/runtime-control/model/runtime-types";
import {
  buildStageProgress,
  type ExecutionStage,
} from "@/features/runtime-control/model/runtime-stage";

export type DashboardRuntimeStageContext = {
  activeWorkId: string;
  activeTitle: string;
  activeStatus: string;
  currentStage: ExecutionStage | null;
  isCycleCompleted: boolean;
  stageProgress: ReturnType<typeof buildStageProgress>;
  stageSummary: string;
  inbox: StageInboxItem[];
};

const EMPTY_STAGE_CONTEXT: DashboardRuntimeStageContext = {
  activeWorkId: "",
  activeTitle: "",
  activeStatus: "",
  currentStage: null,
  isCycleCompleted: false,
  stageProgress: buildStageProgress(null),
  stageSummary: "",
  inbox: [],
};

export function buildDashboardStageContext(
  runtimeSnapshot?: RuntimeSnapshot | null,
): DashboardRuntimeStageContext {
  if (!runtimeSnapshot) {
    return EMPTY_STAGE_CONTEXT;
  }

  const sortedEvents = sortRuntimeEventsByLatest(runtimeSnapshot.events ?? []);
  const { activeStatus, activeTitle, activeWorkId } =
    readRuntimeActiveTaskState(runtimeSnapshot);
  const sortedTasksByLatest = sortWorkTasksByLatest(runtimeSnapshot.tasks ?? [], sortedEvents);
  const taskStatusByWorkId = buildTaskStatusByWorkId(sortedTasksByLatest);
  const { latestTaskStatus, resolvedActiveStatus } = resolveRuntimeActiveStatus({
    activeStatus,
    activeWorkId,
    sortedTasksByLatest,
    taskStatusByWorkId,
  });
  const { currentStage, isCycleCompleted, latestStageEvent } = resolveRuntimeStageState({
    activeWorkId,
    latestTaskStatus,
    resolvedActiveStatus,
    sortedEvents,
  });

  return {
    activeWorkId,
    activeTitle,
    activeStatus: resolvedActiveStatus,
    currentStage,
    isCycleCompleted,
    stageProgress: buildStageProgress(currentStage, {
      completed: isCycleCompleted,
    }),
    stageSummary: resolveRuntimeStageSummary(latestStageEvent, isCycleCompleted),
    inbox: buildStageInbox(sortedEvents, taskStatusByWorkId),
  };
}
