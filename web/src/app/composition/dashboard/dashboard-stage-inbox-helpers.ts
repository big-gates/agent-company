import { truncateMessage } from "@/app/composition/dashboard/dashboard-runtime-presentation";
import {
  resolveBlockedRequiresUserApproval,
  resolveBlockedTransition,
  type StageInboxItem,
  type StageInboxLevel,
} from "@/app/composition/dashboard/dashboard-stage-workflow";
import type { RuntimeEvent, WorkTask } from "@/features/runtime-control/model/runtime-types";
import {
  hasRequiredTransitionEventFields,
  inferDefaultTransition,
  normalizeExecutionStage,
  resolveStageFromTaskStatus,
} from "@/features/runtime-control/model/runtime-stage";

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
