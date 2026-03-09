import type { WorkTask } from "@/features/runtime-control/model/runtime-types";
import {
  assessCodeChangeOnlyTask,
  isCompletedTaskStatus,
} from "@/features/runtime-control/model/runtime-stage";

import { DashboardTaskCodeChangePanel } from "@/app/composition/dashboard/tasks/dashboard-task-code-change-panel";
import { DashboardTaskCardActions } from "@/app/composition/dashboard/tasks/dashboard-task-card-actions";
import { DashboardTaskProgress } from "@/app/composition/dashboard/tasks/dashboard-task-progress";
import {
  buildCodeChangeDodEvidence,
  extractRelatedWorkId,
  isInProgressTaskStatus,
  resolveExecutionModeMeta,
  resolveTaskStatusMeta,
  toFriendlyTaskTitle,
} from "@/app/composition/dashboard/tasks/dashboard-task-presentation";

interface DashboardTaskCardProps {
  agentProgress: number | undefined;
  isDeletePending: boolean;
  isPausePending: boolean;
  isResumePending: boolean;
  isRetryPending: boolean;
  onDeleteTask: (workId: string) => void;
  onPauseTask: (workId: string) => void;
  onResumeTask: (workId: string) => void;
  onRetryTask: (workId: string) => void;
  task: WorkTask;
}

export function DashboardTaskCard({
  agentProgress,
  isDeletePending,
  isPausePending,
  isResumePending,
  isRetryPending,
  onDeleteTask,
  onPauseTask,
  onResumeTask,
  onRetryTask,
  task,
}: DashboardTaskCardProps) {
  const isDone = isCompletedTaskStatus(task.status);
  const isPaused = task.status === "paused";
  const isBlocked = task.status.trim().toLowerCase() === "blocked";
  const isInProgress = isInProgressTaskStatus(task);
  const statusMeta = resolveTaskStatusMeta(task);
  const executionModeMeta = resolveExecutionModeMeta(task);
  const relatedWorkId = extractRelatedWorkId(task);
  const taskTitle = toFriendlyTaskTitle(task);
  const codeChangeDodEvidence = buildCodeChangeDodEvidence(task);
  const codeChangePolicyAssessment = assessCodeChangeOnlyTask({
    title: task.title,
    dod: task.dod,
  });
  const showCodeChangePanel =
    codeChangeDodEvidence !== null ||
    codeChangePolicyAssessment.policyOnlyRequested ||
    codeChangePolicyAssessment.hasSourceFileDod;

  return (
    <article
      className={`ceo-task-item${isDone ? " ceo-task-done" : ""}${isPaused ? " ceo-task-paused" : ""}`}
    >
      <div className="ceo-task-top">
        <span
          className="ceo-task-status-badge"
          style={{
            color: statusMeta.color,
            borderColor: `${statusMeta.color}30`,
            background: `${statusMeta.color}12`,
          }}
        >
          {statusMeta.icon} {statusMeta.label}
        </span>
        {executionModeMeta && (
          <span
            className="ceo-task-status-badge"
            style={{
              color: executionModeMeta.color,
              borderColor: `${executionModeMeta.color}30`,
              background: `${executionModeMeta.color}12`,
              fontSize: "10px",
              marginLeft: "4px",
            }}
          >
            {executionModeMeta.label}
          </span>
        )}
      </div>
      <p className="ceo-task-title">{taskTitle}</p>
      <p className="ceo-task-work-id" title={task.workId}>
        workId: {task.workId}
      </p>
      {!isDone && agentProgress !== undefined && <DashboardTaskProgress agentProgress={agentProgress} />}
      {relatedWorkId && (
        <p className="ceo-task-related" title={relatedWorkId}>
          related: {relatedWorkId}
        </p>
      )}
      {showCodeChangePanel && (
        <DashboardTaskCodeChangePanel
          codeChangeDodEvidence={codeChangeDodEvidence}
          codeChangePolicyAssessment={codeChangePolicyAssessment}
        />
      )}
      {!isDone && (
        <DashboardTaskCardActions
          isBlocked={isBlocked}
          isDeletePending={isDeletePending}
          isInProgress={isInProgress}
          isPausePending={isPausePending}
          isPaused={isPaused}
          isResumePending={isResumePending}
          isRetryPending={isRetryPending}
          onDeleteTask={() => {
            if (!confirm(`정말 삭제하시겠습니까?\n\n${task.workId}`)) {
              return;
            }

            onDeleteTask(task.workId);
          }}
          onPauseTask={() => onPauseTask(task.workId)}
          onResumeTask={() => onResumeTask(task.workId)}
          onRetryTask={() => onRetryTask(task.workId)}
        />
      )}
    </article>
  );
}
