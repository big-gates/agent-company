import type { ComponentProps, Dispatch, SetStateAction } from "react";

import { DashboardAdvancedControls } from "@/app/composition/dashboard/advanced-controls/dashboard-advanced-controls";
import { DashboardApprovalInbox } from "@/app/composition/dashboard/approval/dashboard-approval-inbox";
import { DashboardCommandCenter } from "@/app/composition/dashboard/command-center/dashboard-command-center";
import { DashboardCycleOverview } from "@/app/composition/dashboard/stage/dashboard-cycle-overview";
import type { DashboardDirectiveHeroProps } from "@/app/composition/dashboard/directive/dashboard-directive-hero-props";
import type { DashboardDirectiveInputMode } from "@/app/composition/dashboard/directive/dashboard-directive-hero-types";
import { DashboardInsightsPanel } from "@/app/composition/dashboard/insights/dashboard-insights-panel";
import type { DashboardRuntimeStageContext } from "@/app/composition/dashboard/runtime/dashboard-runtime-stage-context";
import { DashboardTaskSection } from "@/app/composition/dashboard/tasks/dashboard-task-section";
import type { RuntimeMemberScorePolicy } from "@/features/runtime-control/model/runtime-types";

type CommandCenterProps = ComponentProps<typeof DashboardCommandCenter>;
type AdvancedControlsProps = ComponentProps<typeof DashboardAdvancedControls>;
type ApprovalInboxItems = ComponentProps<typeof DashboardApprovalInbox>["items"];
type CycleOverviewProps = ComponentProps<typeof DashboardCycleOverview>;
type InsightsProps = ComponentProps<typeof DashboardInsightsPanel>;
type TaskSectionProps = ComponentProps<typeof DashboardTaskSection>;

interface PendingMutation {
  isPending: boolean;
}

interface PendingMutationWithNoArgs extends PendingMutation {
  mutate: () => void;
}

interface PendingMutationWithArg<TArg> extends PendingMutation {
  mutate: (arg: TArg) => void;
}

export interface DashboardAdvancedControlsState {
  deleteAllRuntimeWorktreesMutation: PendingMutationWithNoArgs;
  deleteRuntimeWorktreeMutation: PendingMutationWithArg<string>;
  executionSettingsDraft: AdvancedControlsProps["executionSettingsDraft"];
  reconcileScalingMutation: PendingMutationWithArg<string>;
  resetExecutionSettingsDraft: AdvancedControlsProps["onResetExecutionSettings"];
  saveExecutionSettingsMutation: PendingMutationWithArg<
    AdvancedControlsProps["executionSettingsDraft"]
  >;
  saveScalingPolicyMutation: PendingMutationWithArg<
    AdvancedControlsProps["scalingPolicyDraft"]
  >;
  scalingPolicyDraft: AdvancedControlsProps["scalingPolicyDraft"];
  setExecutionSettingsDraft: AdvancedControlsProps["setExecutionSettingsDraft"];
  setScalingPolicyDraft: AdvancedControlsProps["setScalingPolicyDraft"];
}

export interface DashboardApprovalFlowState {
  approvalActor: AdvancedControlsProps["approvalActor"];
  approvalToken: AdvancedControlsProps["approvalToken"];
  setApprovalActor: AdvancedControlsProps["onApprovalActorChange"];
  setApprovalToken: AdvancedControlsProps["onApprovalTokenChange"];
}

export interface DashboardDirectiveFlowState {
  canSubmitSimpleDraft: DashboardDirectiveHeroProps["canSubmitSimpleDraft"];
  directiveComplexityWarning: DashboardDirectiveHeroProps["directiveComplexityWarning"];
  directiveInstruction: DashboardDirectiveHeroProps["directiveInstruction"];
  directiveInstructionTrimmed: string;
  directivePriority: DashboardDirectiveHeroProps["directivePriority"];
  directiveRiskLevel: DashboardDirectiveHeroProps["directiveRiskLevel"];
  directiveSubmitDisabled: DashboardDirectiveHeroProps["submitDisabled"];
  draftDirectiveMutation: PendingMutationWithArg<string>;
  handleDirectiveHeroSubmit: DashboardDirectiveHeroProps["onSubmit"];
  handleDirectiveInstructionChange: DashboardDirectiveHeroProps["onDirectiveInstructionChange"];
  handleDirectiveModeChange: (mode: DashboardDirectiveInputMode) => void;
  handleRegenerateSimpleDraft: DashboardDirectiveHeroProps["onRegenerateSimpleDraft"];
  handleScopeReviewedChange: DashboardDirectiveHeroProps["onScopeReviewedChange"];
  handleSimpleDraftGoalChange: DashboardDirectiveHeroProps["onSimpleDraftGoalChange"];
  handleSimpleDraftNonGoalsChange: DashboardDirectiveHeroProps["onSimpleDraftNonGoalsChange"];
  handleSimpleDraftTargetFilesChange: DashboardDirectiveHeroProps["onSimpleDraftTargetFilesChange"];
  handleSimpleDraftVerificationCommandsChange:
    DashboardDirectiveHeroProps["onSimpleDraftVerificationCommandsChange"];
  handleVerificationReviewedChange:
    DashboardDirectiveHeroProps["onVerificationReviewedChange"];
  hasSimpleDraftReady: DashboardDirectiveHeroProps["hasSimpleDraftReady"];
  isSimpleDirectiveMode: DashboardDirectiveHeroProps["isSimpleDirectiveMode"];
  setDirectiveInstruction: DashboardDirectiveHeroProps["onDirectiveInstructionChange"];
  setDirectivePriority: DashboardDirectiveHeroProps["onDirectivePriorityChange"];
  setDirectiveRiskLevel: DashboardDirectiveHeroProps["onDirectiveRiskLevelChange"];
  simpleDirectiveDraft: DashboardDirectiveHeroProps["simpleDirectiveDraft"];
  simpleDirectiveDraftEdit: DashboardDirectiveHeroProps["simpleDirectiveDraftEdit"];
  simpleDraftChecklist: DashboardDirectiveHeroProps["simpleDraftChecklist"];
  submitDirectiveMutation: PendingMutationWithArg<string>;
}

export interface DashboardMemberScorePolicyState {
  applyMemberScorePolicyMutation: PendingMutationWithArg<{
    approvalId?: string;
    policy?: RuntimeMemberScorePolicy;
  }>;
  approveMemberScorePolicyMutation: PendingMutationWithArg<
    RuntimeMemberScorePolicy | undefined
  >;
  memberScorePolicyApplyResult: InsightsProps["memberScorePolicyApplyResult"];
  memberScorePolicyApproveResult: InsightsProps["memberScorePolicyApproveResult"];
  memberScorePolicyPreviewResult: InsightsProps["memberScorePolicyPreviewResult"];
  memberScorePolicyRollbackResult: InsightsProps["memberScorePolicyRollbackResult"];
  previewMemberScorePolicyMutation: PendingMutationWithArg<
    RuntimeMemberScorePolicy | undefined
  >;
  rollbackMemberScorePolicyMutation: PendingMutationWithArg<string | undefined>;
}

export interface DashboardRuntimeActivityState {
  agentProgressMap: TaskSectionProps["agentProgressMap"];
}

export interface DashboardRuntimeInsightsState {
  agentHeatmap: InsightsProps["agentHeatmap"];
  contextWarnings: InsightsProps["contextWarnings"];
  cycleCompletion: InsightsProps["cycleCompletion"];
  directiveHistory: InsightsProps["directiveHistory"];
  experienceStats: InsightsProps["experienceStats"];
  experienceTimeline: InsightsProps["experienceTimeline"];
  memberScoreRecommendationDistance: InsightsProps["memberScoreRecommendationDistance"];
  memberScoreTuning: InsightsProps["memberScoreTuning"];
  nextDirectiveSuggestionText: DashboardDirectiveHeroProps["nextDirectiveSuggestionText"];
  stageInputTokenSummaries: InsightsProps["stageInputTokenSummaries"];
  stageTokenCalibrationSummaries: InsightsProps["stageTokenCalibrationSummaries"];
}

export interface DashboardRuntimeTaskControlsState {
  deleteTaskMutation: PendingMutationWithArg<string>;
  pauseRuntimeMutation: PendingMutationWithNoArgs;
  pauseTaskMutation: PendingMutationWithArg<string>;
  resumeRuntimeMutation: PendingMutationWithNoArgs;
  resumeTaskMutation: PendingMutationWithArg<string>;
  retryTaskMutation: PendingMutationWithArg<string>;
  runtimePaused: DashboardDirectiveHeroProps["runtimePaused"];
}

export interface DashboardStageCoordinationState {
  approvalInboxItems: ApprovalInboxItems;
  applyFollowUpDraft: CycleOverviewProps["onApplyFollowUpDraft"];
  autoFollowUpEnabled: CycleOverviewProps["autoFollowUpEnabled"];
  autoFollowUpHintText: CycleOverviewProps["autoFollowUpHintText"];
  autoFollowUpStopAfterCurrent: CycleOverviewProps["autoFollowUpStopAfterCurrent"];
  canApplyFollowUpDraft: CycleOverviewProps["canApplyFollowUpDraft"];
  canEnableAutoFollowUp: CycleOverviewProps["canEnableAutoFollowUp"];
  compoundFollowUpStatusText: CycleOverviewProps["compoundStatusText"];
  cycleStageItems: CycleOverviewProps["stages"];
  isAdvancedOptionLocked: AdvancedControlsProps["isAdvancedOptionLocked"];
  onToggleAutoFollowUp: CycleOverviewProps["onToggleAutoFollowUp"];
  runtimeStageContext: DashboardRuntimeStageContext;
  setFocusedStage: CycleOverviewProps["onSelectStage"];
  stageSummaryText: CycleOverviewProps["stageSummaryText"];
}

export interface DashboardWorkTasksState {
  activeExecutionMessage: DashboardDirectiveHeroProps["activeExecutionMessage"];
  completedTaskCount: InsightsProps["completedTaskCount"];
  hasMoreWorkTasks: TaskSectionProps["hasMoreWorkTasks"];
  hiddenWorkTaskCount: TaskSectionProps["hiddenWorkTaskCount"];
  inProgressTaskCount: InsightsProps["inProgressTaskCount"];
  isTaskListExpanded: TaskSectionProps["isTaskListExpanded"];
  setIsTaskListExpanded: Dispatch<SetStateAction<boolean>>;
  visibleWorkTasks: TaskSectionProps["visibleWorkTasks"];
  workTasks: TaskSectionProps["workTasks"];
}

export type DashboardCommandCenterPropsModel = CommandCenterProps;

export interface DashboardCommandCenterPanelProps {
  advancedControls: DashboardAdvancedControlsState;
  approvalFlow: DashboardApprovalFlowState;
  directiveFlow: DashboardDirectiveFlowState;
  directiveMessage: string;
  groupOptions: CommandCenterProps["groupOptions"];
  hasChiefTarget: boolean;
  isRefreshingWorktrees: boolean;
  memberScorePolicy: DashboardMemberScorePolicyState;
  normalizedWorkdir: string;
  onRefreshWorktrees: () => void;
  openLogTerminal: () => void;
  runtimeActivity: DashboardRuntimeActivityState;
  runtimeInsights: DashboardRuntimeInsightsState;
  runtimeTaskControls: DashboardRuntimeTaskControlsState;
  runtimeWorktreeItems: AdvancedControlsProps["runtimeWorktreeItems"];
  selectedGroupId: string;
  setSelectedChiefGroupId: CommandCenterProps["onSelectedGroupChange"];
  shouldShowAdvancedRecoveryWarning: boolean;
  stageCoordination: DashboardStageCoordinationState;
  workTasks: DashboardWorkTasksState;
  worktreeRootLabel: string;
}
