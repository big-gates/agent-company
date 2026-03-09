import type { ComponentProps } from "react";

import { DashboardAdvancedControls } from "@/app/composition/dashboard/advanced-controls/dashboard-advanced-controls";
import type { DashboardCommandCenterPanelProps } from "@/app/composition/dashboard/command-center/dashboard-command-center-model";

type AdvancedControlsProps = ComponentProps<typeof DashboardAdvancedControls>;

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
      advancedControls.saveScalingPolicyMutation.mutate(advancedControls.scalingPolicyDraft),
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
