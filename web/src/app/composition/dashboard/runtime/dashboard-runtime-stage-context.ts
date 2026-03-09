import { sortWorkTasksByLatest } from "@/app/composition/dashboard/runtime/dashboard-runtime-presentation";
import {
  buildStageInbox,
  buildTaskStatusByWorkId,
} from "@/app/composition/dashboard/stage/dashboard-stage-inbox-helpers";
import { type StageInboxItem } from "@/app/composition/dashboard/stage/dashboard-stage-workflow";
import type {
  RuntimeEvent,
  RuntimeSnapshot,
} from "@/features/runtime-control/model/runtime-types";
import {
  buildStageProgress,
  isCompletedTaskStatus,
  normalizeExecutionStage,
  type ExecutionStage,
  resolveStageFromTaskStatus,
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

  const sortedEvents = [...(runtimeSnapshot.events ?? [])].sort(
    (a, b) =>
      Date.parse(b.timestamp || "1970-01-01T00:00:00Z") -
      Date.parse(a.timestamp || "1970-01-01T00:00:00Z"),
  );
  const liveState =
    runtimeSnapshot.liveState && typeof runtimeSnapshot.liveState === "object"
      ? (runtimeSnapshot.liveState as Record<string, unknown>)
      : null;
  const activeTaskRaw = liveState?.activeTask;
  const activeTask =
    activeTaskRaw && typeof activeTaskRaw === "object"
      ? (activeTaskRaw as Record<string, unknown>)
      : null;
  const activeWorkId =
    typeof activeTask?.workId === "string" ? activeTask.workId.trim() : "";
  const activeTitle =
    typeof activeTask?.title === "string" ? activeTask.title.trim() : "";
  const activeStatus =
    typeof activeTask?.status === "string" ? activeTask.status.trim() : "";

  const sortedTasksByLatest = sortWorkTasksByLatest(runtimeSnapshot.tasks ?? [], sortedEvents);
  const taskStatusByWorkId = buildTaskStatusByWorkId(sortedTasksByLatest);

  const latestTaskStatus = sortedTasksByLatest[0]?.status?.trim() ?? "";
  const resolvedActiveStatus = activeWorkId
    ? taskStatusByWorkId.get(activeWorkId)?.trim() || activeStatus
    : activeStatus || latestTaskStatus;

  const scopedEvents = activeWorkId
    ? sortedEvents.filter((event) => event.workId === activeWorkId)
    : sortedEvents;
  const latestStageEvent = scopedEvents.find(
    (event) => normalizeExecutionStage(event.stage) !== null,
  );
  const currentStageFromEvent = latestStageEvent
    ? normalizeExecutionStage(latestStageEvent.stage)
    : null;
  const currentStage =
    currentStageFromEvent ?? resolveStageFromTaskStatus(resolvedActiveStatus);
  const latestStageRaw =
    typeof latestStageEvent?.stage === "string"
      ? latestStageEvent.stage.trim().toUpperCase()
      : "";
  const isCycleCompleted =
    isCompletedTaskStatus(resolvedActiveStatus) ||
    isCompletedTaskStatus(latestTaskStatus) ||
    latestStageRaw === "CYCLE_END";

  return {
    activeWorkId,
    activeTitle,
    activeStatus: resolvedActiveStatus,
    currentStage,
    isCycleCompleted,
    stageProgress: buildStageProgress(currentStage, {
      completed: isCycleCompleted,
    }),
    stageSummary:
      latestStageEvent?.message?.trim() ||
      (isCycleCompleted ? "CYCLE_END 승인까지 완료되었습니다." : ""),
    inbox: buildStageInbox(sortedEvents, taskStatusByWorkId),
  };
}
