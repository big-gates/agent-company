import type { ComponentProps } from "react";

import { DashboardCycleOverview } from "@/app/composition/dashboard/stage/dashboard-cycle-overview";
import { DashboardTaskSection } from "@/app/composition/dashboard/tasks/dashboard-task-section";
import type { DashboardCommandCenterPanelProps } from "@/app/composition/dashboard/command-center/dashboard-command-center-model";

type CycleOverviewProps = ComponentProps<typeof DashboardCycleOverview>;
type TaskSectionProps = ComponentProps<typeof DashboardTaskSection>;

export function buildDashboardCycleOverviewProps({
  stageCoordination,
}: DashboardCommandCenterPanelProps): CycleOverviewProps {
  return {
    stages: stageCoordination.cycleStageItems,
    onSelectStage: stageCoordination.setFocusedStage,
    stageSummaryText: stageCoordination.stageSummaryText,
    compoundStatusText: stageCoordination.compoundFollowUpStatusText,
    canApplyFollowUpDraft: stageCoordination.canApplyFollowUpDraft,
    onApplyFollowUpDraft: stageCoordination.applyFollowUpDraft,
    autoFollowUpEnabled: stageCoordination.autoFollowUpEnabled,
    canEnableAutoFollowUp: stageCoordination.canEnableAutoFollowUp,
    autoFollowUpStopAfterCurrent: stageCoordination.autoFollowUpStopAfterCurrent,
    onToggleAutoFollowUp: stageCoordination.onToggleAutoFollowUp,
    autoFollowUpHintText: stageCoordination.autoFollowUpHintText,
  };
}

export function buildDashboardTaskSectionProps({
  runtimeActivity,
  runtimeTaskControls,
  workTasks,
}: DashboardCommandCenterPanelProps): TaskSectionProps {
  return {
    workTasks: workTasks.workTasks,
    visibleWorkTasks: workTasks.visibleWorkTasks,
    agentProgressMap: runtimeActivity.agentProgressMap,
    hasMoreWorkTasks: workTasks.hasMoreWorkTasks,
    hiddenWorkTaskCount: workTasks.hiddenWorkTaskCount,
    isTaskListExpanded: workTasks.isTaskListExpanded,
    isPausePending: runtimeTaskControls.pauseTaskMutation.isPending,
    isResumePending: runtimeTaskControls.resumeTaskMutation.isPending,
    isRetryPending: runtimeTaskControls.retryTaskMutation.isPending,
    isDeletePending: runtimeTaskControls.deleteTaskMutation.isPending,
    onToggleTaskListExpanded: () => workTasks.setIsTaskListExpanded((previous) => !previous),
    onPauseTask: (workId) => runtimeTaskControls.pauseTaskMutation.mutate(workId),
    onResumeTask: (workId) => runtimeTaskControls.resumeTaskMutation.mutate(workId),
    onRetryTask: (workId) => runtimeTaskControls.retryTaskMutation.mutate(workId),
    onDeleteTask: (workId) => runtimeTaskControls.deleteTaskMutation.mutate(workId),
  };
}
