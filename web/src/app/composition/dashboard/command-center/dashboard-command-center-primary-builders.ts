import type { ComponentProps } from "react";

import { DashboardDirectiveHero } from "@/app/composition/dashboard/directive/dashboard-directive-hero";
import { DashboardInsightsPanel } from "@/app/composition/dashboard/insights/dashboard-insights-panel";
import type { DashboardCommandCenterPanelProps } from "@/app/composition/dashboard/command-center/dashboard-command-center-model";

type HeroProps = ComponentProps<typeof DashboardDirectiveHero>;
type InsightsProps = ComponentProps<typeof DashboardInsightsPanel>;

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
      directiveFlow.setDirectiveInstruction(runtimeInsights.nextDirectiveSuggestionText ?? "");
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
    canPreviewMemberScorePolicy: Boolean(runtimeInsights.memberScoreTuning && normalizedWorkdir),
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
    canApproveMemberScorePolicy: Boolean(runtimeInsights.memberScoreTuning && normalizedWorkdir),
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
