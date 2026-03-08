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

export type DashboardCommandCenterPropsModel = CommandCenterProps;

export type DashboardCommandCenterPanelProps = {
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
  isRefreshingWorktrees: boolean;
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
  normalizedWorkdir: string;
  onRefreshWorktrees: () => void;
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
};
