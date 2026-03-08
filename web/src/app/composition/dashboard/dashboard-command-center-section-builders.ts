import type { ComponentProps } from "react";

import { DashboardAdvancedControls } from "@/app/composition/dashboard/dashboard-advanced-controls";
import { DashboardCycleOverview } from "@/app/composition/dashboard/dashboard-cycle-overview";
import { DashboardDirectiveHero } from "@/app/composition/dashboard/dashboard-directive-hero";
import { DashboardInsightsPanel } from "@/app/composition/dashboard/dashboard-insights-panel";
import { DashboardTaskSection } from "@/app/composition/dashboard/dashboard-task-section";
import type { DashboardCommandCenterPanelProps } from "@/app/composition/dashboard/dashboard-command-center-panel-types";

type HeroProps = ComponentProps<typeof DashboardDirectiveHero>;
type InsightsProps = ComponentProps<typeof DashboardInsightsPanel>;
type CycleOverviewProps = ComponentProps<typeof DashboardCycleOverview>;
type TaskSectionProps = ComponentProps<typeof DashboardTaskSection>;
type AdvancedControlsProps = ComponentProps<typeof DashboardAdvancedControls>;

export function buildDashboardHeroProps({
  directiveFlow,
  directiveMessage,
  hasChiefTarget,
  normalizedWorkdir,
  runtimeInsights,
  runtimeTaskControls,
  workTasks,
}: DashboardCommandCenterPanelProps): HeroProps {
  return {
    hasChiefTarget,
    isSimpleDirectiveMode: directiveFlow.isSimpleDirectiveMode,
    directiveInstruction: directiveFlow.directiveInstruction,
    directivePriority: directiveFlow.directivePriority,
    directiveRiskLevel: directiveFlow.directiveRiskLevel,
    nextDirectiveSuggestionText: runtimeInsights.nextDirectiveSuggestionText,
    onApplyNextDirectiveSuggestion: () => {
      directiveFlow.setDirectiveInstruction(
        runtimeInsights.nextDirectiveSuggestionText ?? "",
      );
    },
    onSelectSimpleMode: () => directiveFlow.handleDirectiveModeChange("simple"),
    onSelectAdvancedMode: () => directiveFlow.handleDirectiveModeChange("advanced"),
    onDirectiveInstructionChange: directiveFlow.handleDirectiveInstructionChange,
    onDirectivePriorityChange: directiveFlow.setDirectivePriority,
    onDirectiveRiskLevelChange: directiveFlow.setDirectiveRiskLevel,
    onSubmit: directiveFlow.handleDirectiveHeroSubmit,
    simpleDirectiveDraft: directiveFlow.simpleDirectiveDraft,
    simpleDirectiveDraftEdit: directiveFlow.simpleDirectiveDraftEdit,
    simpleDraftChecklist: directiveFlow.simpleDraftChecklist,
    onSimpleDraftGoalChange: directiveFlow.handleSimpleDraftGoalChange,
    onSimpleDraftTargetFilesChange: directiveFlow.handleSimpleDraftTargetFilesChange,
    onSimpleDraftVerificationCommandsChange:
      directiveFlow.handleSimpleDraftVerificationCommandsChange,
    onSimpleDraftNonGoalsChange: directiveFlow.handleSimpleDraftNonGoalsChange,
    onScopeReviewedChange: directiveFlow.handleScopeReviewedChange,
    onVerificationReviewedChange: directiveFlow.handleVerificationReviewedChange,
    onRegenerateSimpleDraft: directiveFlow.handleRegenerateSimpleDraft,
    canRegenerateSimpleDraft:
      !directiveFlow.draftDirectiveMutation.isPending &&
      Boolean(directiveFlow.directiveInstructionTrimmed),
    hasSimpleDraftReady: directiveFlow.hasSimpleDraftReady,
    canSubmitSimpleDraft: directiveFlow.canSubmitSimpleDraft,
    isSubmitPending: directiveFlow.submitDirectiveMutation.isPending,
    isDraftPending: directiveFlow.draftDirectiveMutation.isPending,
    submitDisabled: directiveFlow.directiveSubmitDisabled,
    directiveMessage,
    directiveComplexityWarning: directiveFlow.directiveComplexityWarning,
    activeExecutionMessage: workTasks.activeExecutionMessage,
    showRuntimeControls: Boolean(normalizedWorkdir),
    runtimePaused: runtimeTaskControls.runtimePaused,
    isPauseRuntimePending: runtimeTaskControls.pauseRuntimeMutation.isPending,
    isResumeRuntimePending: runtimeTaskControls.resumeRuntimeMutation.isPending,
    onPauseRuntime: () => runtimeTaskControls.pauseRuntimeMutation.mutate(),
    onResumeRuntime: () => runtimeTaskControls.resumeRuntimeMutation.mutate(),
  };
}

export function buildDashboardInsightsProps({
  memberScorePolicy,
  normalizedWorkdir,
  runtimeInsights,
  workTasks,
  stageCoordination,
}: DashboardCommandCenterPanelProps): InsightsProps {
  return {
    inProgressTaskCount: workTasks.inProgressTaskCount,
    inboxCount: stageCoordination.runtimeStageContext.inbox.length,
    completedTaskCount: workTasks.completedTaskCount,
    stageInputTokenSummaries: runtimeInsights.stageInputTokenSummaries,
    stageTokenCalibrationSummaries: runtimeInsights.stageTokenCalibrationSummaries,
    contextWarnings: runtimeInsights.contextWarnings,
    memberScoreTuning: runtimeInsights.memberScoreTuning,
    memberScoreRecommendationDistance: runtimeInsights.memberScoreRecommendationDistance,
    canPreviewMemberScorePolicy: Boolean(
      runtimeInsights.memberScoreTuning && normalizedWorkdir,
    ),
    isPreviewMemberScorePolicyPending:
      memberScorePolicy.previewMemberScorePolicyMutation.isPending,
    onPreviewMemberScorePolicy: () => {
      if (!runtimeInsights.memberScoreTuning) {
        return;
      }
      memberScorePolicy.previewMemberScorePolicyMutation.mutate(
        runtimeInsights.memberScoreTuning.recommended,
      );
    },
    canApproveMemberScorePolicy: Boolean(
      runtimeInsights.memberScoreTuning && normalizedWorkdir,
    ),
    isApproveMemberScorePolicyPending:
      memberScorePolicy.approveMemberScorePolicyMutation.isPending,
    onApproveMemberScorePolicy: () => {
      if (!runtimeInsights.memberScoreTuning) {
        return;
      }
      memberScorePolicy.approveMemberScorePolicyMutation.mutate(
        runtimeInsights.memberScoreTuning.recommended,
      );
    },
    canApplyMemberScorePolicy: Boolean(
      runtimeInsights.memberScoreTuning &&
        normalizedWorkdir &&
        memberScorePolicy.memberScorePolicyApproveResult?.approvalId,
    ),
    isApplyMemberScorePolicyPending:
      memberScorePolicy.applyMemberScorePolicyMutation.isPending,
    onApplyMemberScorePolicy: () => {
      if (
        !runtimeInsights.memberScoreTuning ||
        !memberScorePolicy.memberScorePolicyApproveResult?.approvalId
      ) {
        return;
      }
      memberScorePolicy.applyMemberScorePolicyMutation.mutate({
        policy: runtimeInsights.memberScoreTuning.recommended,
        approvalId: memberScorePolicy.memberScorePolicyApproveResult.approvalId,
      });
    },
    canRollbackMemberScorePolicy: Boolean(normalizedWorkdir),
    isRollbackMemberScorePolicyPending:
      memberScorePolicy.rollbackMemberScorePolicyMutation.isPending,
    onRollbackMemberScorePolicy: () =>
      memberScorePolicy.rollbackMemberScorePolicyMutation.mutate("dashboard one-click"),
    memberScorePolicyPreviewResult: memberScorePolicy.memberScorePolicyPreviewResult,
    memberScorePolicyApproveResult: memberScorePolicy.memberScorePolicyApproveResult,
    memberScorePolicyApplyResult: memberScorePolicy.memberScorePolicyApplyResult,
    memberScorePolicyRollbackResult: memberScorePolicy.memberScorePolicyRollbackResult,
    experienceStats: runtimeInsights.experienceStats,
    agentHeatmap: runtimeInsights.agentHeatmap,
    cycleCompletion: runtimeInsights.cycleCompletion,
    directiveHistory: runtimeInsights.directiveHistory,
    experienceTimeline: runtimeInsights.experienceTimeline,
  };
}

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
    onToggleTaskListExpanded: () =>
      workTasks.setIsTaskListExpanded((previous) => !previous),
    onPauseTask: (workId) => runtimeTaskControls.pauseTaskMutation.mutate(workId),
    onResumeTask: (workId) => runtimeTaskControls.resumeTaskMutation.mutate(workId),
    onRetryTask: (workId) => runtimeTaskControls.retryTaskMutation.mutate(workId),
    onDeleteTask: (workId) => runtimeTaskControls.deleteTaskMutation.mutate(workId),
  };
}

export function buildDashboardAdvancedControlsProps({
  advancedControls,
  approvalFlow,
  isRefreshingWorktrees,
  normalizedWorkdir,
  onRefreshWorktrees,
  openLogTerminal,
  runtimeWorktreeItems,
  selectedGroupId,
  shouldShowAdvancedRecoveryWarning,
  stageCoordination,
  worktreeRootLabel,
}: DashboardCommandCenterPanelProps): AdvancedControlsProps {
  return {
    showTerminalButton: Boolean(normalizedWorkdir),
    onOpenTerminal: openLogTerminal,
    shouldShowAdvancedRecoveryWarning,
    isAdvancedOptionLocked: stageCoordination.isAdvancedOptionLocked,
    executionSettingsDraft: advancedControls.executionSettingsDraft,
    setExecutionSettingsDraft: advancedControls.setExecutionSettingsDraft,
    onResetExecutionSettings: advancedControls.resetExecutionSettingsDraft,
    onSaveExecutionSettings: () =>
      advancedControls.saveExecutionSettingsMutation.mutate(
        advancedControls.executionSettingsDraft,
      ),
    isSaveExecutionSettingsPending:
      advancedControls.saveExecutionSettingsMutation.isPending,
    worktreeRootLabel,
    runtimeWorktreeItems,
    isRefreshingWorktrees,
    onRefreshWorktrees,
    isDeleteAllWorktreesPending:
      advancedControls.deleteAllRuntimeWorktreesMutation.isPending,
    onDeleteAllWorktrees: () =>
      advancedControls.deleteAllRuntimeWorktreesMutation.mutate(),
    isDeleteWorktreePending: advancedControls.deleteRuntimeWorktreeMutation.isPending,
    onDeleteWorktree: (key) => advancedControls.deleteRuntimeWorktreeMutation.mutate(key),
    scalingPolicyDraft: advancedControls.scalingPolicyDraft,
    setScalingPolicyDraft: advancedControls.setScalingPolicyDraft,
    canSaveScalingPolicy: Boolean(normalizedWorkdir),
    isSaveScalingPolicyPending: advancedControls.saveScalingPolicyMutation.isPending,
    onSaveScalingPolicy: () =>
      advancedControls.saveScalingPolicyMutation.mutate(
        advancedControls.scalingPolicyDraft,
      ),
    canReconcileScaling: Boolean(normalizedWorkdir && selectedGroupId),
    isReconcileScalingPending: advancedControls.reconcileScalingMutation.isPending,
    onReconcileScaling: () =>
      advancedControls.reconcileScalingMutation.mutate("dashboard-manual"),
    approvalActor: approvalFlow.approvalActor,
    approvalToken: approvalFlow.approvalToken,
    onApprovalActorChange: approvalFlow.setApprovalActor,
    onApprovalTokenChange: approvalFlow.setApprovalToken,
  };
}
