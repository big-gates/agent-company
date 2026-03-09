import type { WorkTask } from "@/features/runtime-control/model/runtime-types";
import {
  assessCodeChangeOnlyTask,
  isCompletedTaskStatus,
} from "@/features/runtime-control/model/runtime-stage";

import { DashboardTaskCodeChangePanel } from "@/app/composition/dashboard/dashboard-task-code-change-panel";
import {
  buildCodeChangeDodEvidence,
  extractRelatedWorkId,
  isInProgressTaskStatus,
  resolveExecutionModeMeta,
  resolveTaskStatusMeta,
  toFriendlyTaskTitle,
} from "@/app/composition/dashboard/dashboard-task-presentation";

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
      {!isDone && agentProgress !== undefined && (
        <div style={{ marginTop: "6px" }}>
          <div
            style={{
              height: "4px",
              borderRadius: "2px",
              background: "#1e293b",
              overflow: "hidden",
            }}
          >
            <div
              style={{
                height: "100%",
                width: `${agentProgress}%`,
                background: "#38bdf8",
                transition: "width 0.3s ease",
              }}
            />
          </div>
          <span style={{ fontSize: "11px", color: "#94a3b8" }}>
            WORK {agentProgress}%
          </span>
        </div>
      )}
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
        <div className="ceo-task-actions">
          {isBlocked ? (
            <button
              type="button"
              className="ceo-btn-primary"
              disabled={isRetryPending}
              onClick={() => onRetryTask(task.workId)}
            >
              ↻ 재시도
            </button>
          ) : !isPaused ? (
            <button
              type="button"
              className="ceo-btn-ghost"
              disabled={isPausePending}
              onClick={() => onPauseTask(task.workId)}
            >
              ⏸ 일시정지
            </button>
          ) : (
            <button
              type="button"
              className="ceo-btn-ghost"
              disabled={isResumePending}
              onClick={() => onResumeTask(task.workId)}
            >
              ▶ 재개
            </button>
          )}
          <button
            type="button"
            className="ceo-btn-danger"
            disabled={isDeletePending || isInProgress}
            title={isInProgress ? "실행 중 업무는 먼저 일시정지하세요" : undefined}
            onClick={() => {
              if (!confirm(`정말 삭제하시겠습니까?\n\n${task.workId}`)) {
                return;
              }

              onDeleteTask(task.workId);
            }}
          >
            삭제
          </button>
        </div>
      )}
    </article>
  );
}
