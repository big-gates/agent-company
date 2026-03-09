interface DashboardTaskCardActionsProps {
  isBlocked: boolean;
  isDeletePending: boolean;
  isInProgress: boolean;
  isPausePending: boolean;
  isPaused: boolean;
  isResumePending: boolean;
  isRetryPending: boolean;
  onDeleteTask: () => void;
  onPauseTask: () => void;
  onResumeTask: () => void;
  onRetryTask: () => void;
}

export function DashboardTaskCardActions({
  isBlocked,
  isDeletePending,
  isInProgress,
  isPausePending,
  isPaused,
  isResumePending,
  isRetryPending,
  onDeleteTask,
  onPauseTask,
  onResumeTask,
  onRetryTask,
}: DashboardTaskCardActionsProps) {
  return (
    <div className="ceo-task-actions">
      {isBlocked ? (
        <button
          type="button"
          className="ceo-btn-primary"
          disabled={isRetryPending}
          onClick={onRetryTask}
        >
          ↻ 재시도
        </button>
      ) : !isPaused ? (
        <button
          type="button"
          className="ceo-btn-ghost"
          disabled={isPausePending}
          onClick={onPauseTask}
        >
          ⏸ 일시정지
        </button>
      ) : (
        <button
          type="button"
          className="ceo-btn-ghost"
          disabled={isResumePending}
          onClick={onResumeTask}
        >
          ▶ 재개
        </button>
      )}
      <button
        type="button"
        className="ceo-btn-danger"
        disabled={isDeletePending || isInProgress}
        title={isInProgress ? "실행 중 업무는 먼저 일시정지하세요" : undefined}
        onClick={onDeleteTask}
      >
        삭제
      </button>
    </div>
  );
}
