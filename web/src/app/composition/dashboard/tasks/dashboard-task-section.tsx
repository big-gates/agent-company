import type { WorkTask } from "@/features/runtime-control/model/runtime-types";

import { DashboardTaskCard } from "@/app/composition/dashboard/tasks/dashboard-task-card";

interface DashboardTaskSectionProps {
  workTasks: WorkTask[];
  visibleWorkTasks: WorkTask[];
  agentProgressMap: Record<string, number>;
  hasMoreWorkTasks: boolean;
  hiddenWorkTaskCount: number;
  isTaskListExpanded: boolean;
  isPausePending: boolean;
  isResumePending: boolean;
  isRetryPending: boolean;
  isDeletePending: boolean;
  onToggleTaskListExpanded: () => void;
  onPauseTask: (workId: string) => void;
  onResumeTask: (workId: string) => void;
  onRetryTask: (workId: string) => void;
  onDeleteTask: (workId: string) => void;
}

export function DashboardTaskSection({
  workTasks,
  visibleWorkTasks,
  agentProgressMap,
  hasMoreWorkTasks,
  hiddenWorkTaskCount,
  isTaskListExpanded,
  isPausePending,
  isResumePending,
  isRetryPending,
  isDeletePending,
  onToggleTaskListExpanded,
  onPauseTask,
  onResumeTask,
  onRetryTask,
  onDeleteTask,
}: DashboardTaskSectionProps) {
  return (
    <section className="ceo-tasks-section">
      <header className="ceo-section-header">
        <span>📋 업무 현황</span>
        {workTasks.length > 0 && (
          <span className="ceo-badge">{workTasks.length}</span>
        )}
      </header>
      {workTasks.length === 0 ? (
        <div className="ceo-empty-state">
          <span>🏢</span>
          <p>진행 중인 업무가 없습니다</p>
        </div>
      ) : (
        <div className="ceo-task-list">
          {visibleWorkTasks.map((task) => (
            <DashboardTaskCard
              key={task.workId}
              task={task}
              agentProgress={agentProgressMap[task.workId]}
              isDeletePending={isDeletePending}
              isPausePending={isPausePending}
              isResumePending={isResumePending}
              isRetryPending={isRetryPending}
              onDeleteTask={onDeleteTask}
              onPauseTask={onPauseTask}
              onResumeTask={onResumeTask}
              onRetryTask={onRetryTask}
            />
          ))}
          {hasMoreWorkTasks && (
            <button
              type="button"
              className="ceo-btn-ghost"
              onClick={onToggleTaskListExpanded}
            >
              {isTaskListExpanded ? "접기" : `더보기 (${hiddenWorkTaskCount}개)`}
            </button>
          )}
        </div>
      )}
    </section>
  );
}
