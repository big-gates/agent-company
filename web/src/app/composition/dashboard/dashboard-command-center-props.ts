import type { ComponentProps } from "react";

import { DashboardCommandCenter } from "@/app/composition/dashboard/dashboard-command-center";
import type { useDashboardAdvancedControls } from "@/app/composition/dashboard/use-dashboard-advanced-controls";
import type { useDashboardApprovalFlow } from "@/app/composition/dashboard/use-dashboard-approval-flow";
import type { useDashboardDirectiveFlow } from "@/app/composition/dashboard/use-dashboard-directive-flow";
import type { useDashboardMemberScorePolicy } from "@/app/composition/dashboard/use-dashboard-member-score-policy";
import type { useDashboardRuntimeActivity } from "@/app/composition/dashboard/use-dashboard-runtime-activity";
import type { useDashboardRuntimeInsights } from "@/app/composition/dashboard/use-dashboard-runtime-insights";
import type { useDashboardRuntimeTaskControls } from "@/app/composition/dashboard/use-dashboard-runtime-task-controls";
import type { useDashboardStageCoordination } from "@/app/composition/dashboard/use-dashboard-stage-coordination";
import type { useDashboardWorkTasks } from "@/app/composition/dashboard/use-dashboard-work-tasks";

type CommandCenterProps = ComponentProps<typeof DashboardCommandCenter>;
type AdvancedControlsState = ReturnType<typeof useDashboardAdvancedControls>;
type ApprovalFlowState = ReturnType<typeof useDashboardApprovalFlow>;
type DirectiveFlowState = ReturnType<typeof useDashboardDirectiveFlow>;
type MemberScorePolicyState = ReturnType<typeof useDashboardMemberScorePolicy>;
type RuntimeActivityState = ReturnType<typeof useDashboardRuntimeActivity>;
type RuntimeInsightsState = ReturnType<typeof useDashboardRuntimeInsights>;
type RuntimeTaskControlsState = ReturnType<typeof useDashboardRuntimeTaskControls>;
type StageCoordinationState = ReturnType<typeof useDashboardStageCoordination>;
type WorkTasksState = ReturnType<typeof useDashboardWorkTasks>;

type UseDashboardCommandCenterPropsParams = {
  advancedControls: Pick<
    AdvancedControlsState,
    | "deleteAllRuntimeWorktreesMutation"
    | "deleteRuntimeWorktreeMutation"
    | "executionSettingsDraft"
    | "reconcileScalingMutation"
    | "resetExecutionSettingsDraft"
    | "saveExecutionSettingsMutation"
    | "saveScalingPolicyMutation"
    | "scalingPolicyDraft"
    | "setExecutionSettingsDraft"
    | "setScalingPolicyDraft"
  >;
  approvalFlow: Pick<
    ApprovalFlowState,
    | "approvalActor"
    | "approvalToken"
    | "setApprovalActor"
    | "setApprovalToken"
  >;
  directiveFlow: Pick<
    DirectiveFlowState,
    | "canSubmitSimpleDraft"
    | "directiveComplexityWarning"
    | "directiveInstruction"
    | "directiveInstructionTrimmed"
    | "directivePriority"
    | "directiveRiskLevel"
    | "directiveSubmitDisabled"
    | "draftDirectiveMutation"
    | "handleDirectiveHeroSubmit"
    | "handleDirectiveInstructionChange"
    | "handleDirectiveModeChange"
    | "handleRegenerateSimpleDraft"
    | "handleScopeReviewedChange"
    | "handleSimpleDraftGoalChange"
    | "handleSimpleDraftNonGoalsChange"
    | "handleSimpleDraftTargetFilesChange"
    | "handleSimpleDraftVerificationCommandsChange"
    | "handleVerificationReviewedChange"
    | "hasSimpleDraftReady"
    | "isSimpleDirectiveMode"
    | "setDirectiveInstruction"
    | "setDirectivePriority"
    | "setDirectiveRiskLevel"
    | "simpleDirectiveDraft"
    | "simpleDirectiveDraftEdit"
    | "simpleDraftChecklist"
    | "submitDirectiveMutation"
  >;
  directiveMessage: string;
  groupOptions: CommandCenterProps["groupOptions"];
  hasChiefTarget: boolean;
  normalizedWorkdir: string;
  openLogTerminal: () => void;
  runtimeActivity: Pick<RuntimeActivityState, "agentProgressMap">;
  runtimeInsights: Pick<
    RuntimeInsightsState,
    | "agentHeatmap"
    | "contextWarnings"
    | "cycleCompletion"
    | "directiveHistory"
    | "experienceStats"
    | "experienceTimeline"
    | "memberScoreRecommendationDistance"
    | "memberScoreTuning"
    | "nextDirectiveSuggestionText"
    | "stageInputTokenSummaries"
    | "stageTokenCalibrationSummaries"
  >;
  runtimeTaskControls: Pick<
    RuntimeTaskControlsState,
    | "deleteTaskMutation"
    | "pauseRuntimeMutation"
    | "pauseTaskMutation"
    | "resumeRuntimeMutation"
    | "resumeTaskMutation"
    | "retryTaskMutation"
    | "runtimePaused"
  >;
  runtimeWorktreeItems: CommandCenterProps["advancedControlsProps"]["runtimeWorktreeItems"];
  selectedGroupId: string;
  setSelectedChiefGroupId: CommandCenterProps["onSelectedGroupChange"];
  shouldShowAdvancedRecoveryWarning: boolean;
  stageCoordination: Pick<
    StageCoordinationState,
    | "approvalInboxItems"
    | "applyFollowUpDraft"
    | "autoFollowUpEnabled"
    | "autoFollowUpHintText"
    | "autoFollowUpStopAfterCurrent"
    | "canApplyFollowUpDraft"
    | "canEnableAutoFollowUp"
    | "compoundFollowUpStatusText"
    | "cycleStageItems"
    | "isAdvancedOptionLocked"
    | "onToggleAutoFollowUp"
    | "runtimeStageContext"
    | "setFocusedStage"
    | "stageSummaryText"
  >;
  workTasks: Pick<
    WorkTasksState,
    | "activeExecutionMessage"
    | "completedTaskCount"
    | "hasMoreWorkTasks"
    | "hiddenWorkTaskCount"
    | "inProgressTaskCount"
    | "isTaskListExpanded"
    | "setIsTaskListExpanded"
    | "visibleWorkTasks"
    | "workTasks"
  >;
  worktreeRootLabel: string;
  isRefreshingWorktrees: boolean;
  onRefreshWorktrees: () => void;
  memberScorePolicy: Pick<
    MemberScorePolicyState,
    | "applyMemberScorePolicyMutation"
    | "approveMemberScorePolicyMutation"
    | "memberScorePolicyApplyResult"
    | "memberScorePolicyApproveResult"
    | "memberScorePolicyPreviewResult"
    | "memberScorePolicyRollbackResult"
    | "previewMemberScorePolicyMutation"
    | "rollbackMemberScorePolicyMutation"
  >;
};

export function getDashboardCommandCenterProps({
  advancedControls,
  approvalFlow,
  directiveFlow,
  directiveMessage,
  groupOptions,
  hasChiefTarget,
  isRefreshingWorktrees,
  memberScorePolicy,
  normalizedWorkdir,
  onRefreshWorktrees,
  openLogTerminal,
  runtimeActivity,
  runtimeInsights,
  runtimeTaskControls,
  runtimeWorktreeItems,
  selectedGroupId,
  setSelectedChiefGroupId,
  shouldShowAdvancedRecoveryWarning,
  stageCoordination,
  workTasks,
  worktreeRootLabel,
}: UseDashboardCommandCenterPropsParams): CommandCenterProps {
  return {
    groupOptions,
    selectedGroupId,
    onSelectedGroupChange: setSelectedChiefGroupId,
    heroProps: {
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
    },
    insightsProps: {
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
    },
    cycleOverviewProps: {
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
    },
    approvalInboxItems: stageCoordination.approvalInboxItems,
    taskSectionProps: {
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
    },
    advancedControlsProps: {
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
    },
  };
}
