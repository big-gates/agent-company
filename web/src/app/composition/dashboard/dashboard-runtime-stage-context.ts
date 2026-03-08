import {
  sortWorkTasksByLatest,
  truncateMessage,
} from "@/app/composition/dashboard/dashboard-runtime-presentation";
import {
  resolveBlockedRequiresUserApproval,
  resolveBlockedTransition,
  type StageInboxItem,
  type StageInboxLevel,
} from "@/app/composition/dashboard/dashboard-stage-workflow";
import type {
  RuntimeEvent,
  RuntimeSnapshot,
} from "@/features/runtime-control/model/runtime-types";
import {
  buildStageProgress,
  hasRequiredTransitionEventFields,
  inferDefaultTransition,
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

const INBOX_PRIORITY: Record<StageInboxLevel, number> = {
  critical: 0,
  attention: 1,
  info: 2,
};

function buildStageInbox(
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
    const normalizedStage = normalizeExecutionStage(event.stage);
    const stageUpper = (event.stage || "").toUpperCase();

    if (stageUpper === "BLOCKED") {
      const actualStatus = taskStatusByWorkId.get(workId) ?? "";
      const actualStage = resolveStageFromTaskStatus(actualStatus);

      if (actualStage === "REVIEW") {
        const transition = inferDefaultTransition("REVIEW");
        inbox.push({
          id: `review-${workId}-${event.timestamp}`,
          stage: "REVIEW",
          level: "attention",
          workId,
          title: event.title?.trim() || workId,
          reason: truncateMessage("REVIEW 증빙 확인 후 승인 또는 재작업 지시 필요", 110),
          updatedAt: event.timestamp,
          fromStage: transition?.fromStage,
          toStage: transition?.toStage,
          transitionKey: transition?.transitionKey,
          requiresUserApproval: false,
          hasRequiredStructuredFields: true,
        });
        continue;
      }

      if (actualStage === "WORK") {
        const transition = inferDefaultTransition("WORK");
        inbox.push({
          id: `work-${workId}-${event.timestamp}`,
          stage: "WORK",
          level: "info",
          workId,
          title: event.title?.trim() || workId,
          reason: truncateMessage(
            "WORK 실행 중입니다. 자동 승인과 별개로 작업이 끝나면 REVIEW 단계로 이동합니다.",
            110,
          ),
          updatedAt: event.timestamp,
          fromStage: transition?.fromStage,
          toStage: transition?.toStage,
          transitionKey: transition?.transitionKey,
          requiresUserApproval: false,
          hasRequiredStructuredFields: true,
        });
        continue;
      }

      if (actualStage !== null) {
        continue;
      }

      const rawReason = event.message || "승인 대기 상태입니다.";
      const hasRequiredStructuredFields = hasRequiredTransitionEventFields(event, {
        requireApprovalFlag: true,
      });
      const blockedTransition = resolveBlockedTransition(event);
      const requiresUserApproval = resolveBlockedRequiresUserApproval(
        event,
        blockedTransition,
      );

      inbox.push({
        id: `blocked-${workId}-${event.timestamp}`,
        stage: "BLOCKED",
        level: "critical",
        workId,
        title: event.title?.trim() || workId,
        reason: truncateMessage(rawReason, 110),
        rawReason,
        source: event.source?.trim() || undefined,
        updatedAt: event.timestamp,
        fromStage: blockedTransition?.fromStage,
        toStage: blockedTransition?.toStage,
        transitionKey: blockedTransition?.transitionKey,
        requiresUserApproval,
        hasRequiredStructuredFields,
      });
      continue;
    }

    if (normalizedStage === "PLAN") {
      const transition = inferDefaultTransition("PLAN");
      inbox.push({
        id: `plan-${workId}-${event.timestamp}`,
        stage: "PLAN",
        level: "attention",
        workId,
        title: event.title?.trim() || workId,
        reason: truncateMessage("PLAN 확정 여부를 확인하고 WORK 진입 승인 필요", 110),
        updatedAt: event.timestamp,
        fromStage: transition?.fromStage,
        toStage: transition?.toStage,
        transitionKey: transition?.transitionKey,
        requiresUserApproval: false,
        hasRequiredStructuredFields: true,
      });
      continue;
    }

    if (normalizedStage === "WORK") {
      const transition = inferDefaultTransition("WORK");
      inbox.push({
        id: `work-${workId}-${event.timestamp}`,
        stage: "WORK",
        level: "info",
        workId,
        title: event.title?.trim() || workId,
        reason: truncateMessage(
          "WORK 실행 중입니다. 자동 승인과 별개로 작업이 끝나면 REVIEW 단계로 이동합니다.",
          110,
        ),
        updatedAt: event.timestamp,
        fromStage: transition?.fromStage,
        toStage: transition?.toStage,
        transitionKey: transition?.transitionKey,
        requiresUserApproval: false,
        hasRequiredStructuredFields: true,
      });
      continue;
    }

    if (normalizedStage === "REVIEW") {
      const transition = inferDefaultTransition("REVIEW");
      inbox.push({
        id: `review-${workId}-${event.timestamp}`,
        stage: "REVIEW",
        level: "attention",
        workId,
        title: event.title?.trim() || workId,
        reason: truncateMessage("REVIEW 증빙 확인 후 승인 또는 재작업 지시 필요", 110),
        updatedAt: event.timestamp,
        fromStage: transition?.fromStage,
        toStage: transition?.toStage,
        transitionKey: transition?.transitionKey,
        requiresUserApproval: false,
        hasRequiredStructuredFields: true,
      });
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
  const taskStatusByWorkId = new Map<string, string>();
  for (const task of sortedTasksByLatest) {
    const workId = task.workId?.trim();
    if (!workId || taskStatusByWorkId.has(workId)) {
      continue;
    }
    taskStatusByWorkId.set(workId, task.status ?? "");
  }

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
