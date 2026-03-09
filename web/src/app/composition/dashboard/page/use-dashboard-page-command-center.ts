import type { QueryClient } from "@tanstack/react-query";

import { getDashboardCommandCenterProps } from "@/app/composition/dashboard/command-center/dashboard-command-center-props";
import { useDashboardApprovalFlow } from "@/app/composition/dashboard/approval/use-dashboard-approval-flow";
import { useDashboardAdvancedControls } from "@/app/composition/dashboard/advanced-controls/use-dashboard-advanced-controls";
import { useDashboardDirectiveFlow } from "@/app/composition/dashboard/directive/use-dashboard-directive-flow";
import { useDashboardMemberScorePolicy } from "@/app/composition/dashboard/insights/use-dashboard-member-score-policy";
import { useDashboardPageEffects } from "@/app/composition/dashboard/page/use-dashboard-page-effects";
import { useDashboardPageRuntimeContext } from "@/app/composition/dashboard/page/use-dashboard-page-runtime-context";
import { useDashboardRuntimeTaskControls } from "@/app/composition/dashboard/tasks/use-dashboard-runtime-task-controls";
import { useDashboardStageCoordination } from "@/app/composition/dashboard/stage/use-dashboard-stage-coordination";
import { useDashboardWorkTasks } from "@/app/composition/dashboard/tasks/use-dashboard-work-tasks";
import { toUiErrorMessage } from "@/app/composition/dashboard/runtime/dashboard-runtime-presentation";

interface UseDashboardPageCommandCenterParams {
  normalizedWorkdir: string;
  queryClient: QueryClient;
  runtimeContext: ReturnType<typeof useDashboardPageRuntimeContext>;
  setDirectiveMessage: (message: string) => void;
  workdirs: string[];
}

export function useDashboardPageCommandCenter({
  normalizedWorkdir,
  queryClient,
  runtimeContext,
  setDirectiveMessage,
  workdirs,
}: UseDashboardPageCommandCenterParams) {
  const {
    agentsQuery,
    hasChiefTarget,
    orgChartQuery,
    registerAgentAliases,
    reportCenter,
    runtimeActivity,
    runtimeInsights,
    runtimeSettingsQuery,
    runtimeStatusQuery,
    runtimeWorktreeItems,
    runtimeWorktreesQuery,
    scalingPolicyQuery,
    selectedChiefAgentId,
    selectedGroupId,
    setSelectedChiefGroupId,
  } = runtimeContext;

  const directiveFlow = useDashboardDirectiveFlow({
    normalizedWorkdir,
    hasChiefTarget,
    queryClient,
    selectedChiefAgentId,
    selectedGroupId,
    setDirectiveMessage,
    toUiErrorMessage,
  });

  useDashboardPageEffects({
    agents: agentsQuery.data,
    normalizedWorkdir,
    operatingMode: orgChartQuery.data?.operatingMode,
    registerAgentAliases,
    setDirectiveMessage,
    setDirectiveOperatingMode: directiveFlow.setDirectiveOperatingMode,
  });

  const memberScorePolicy = useDashboardMemberScorePolicy({
    normalizedWorkdir,
    queryClient,
    setDirectiveMessage,
    toUiErrorMessage,
  });
  const advancedControls = useDashboardAdvancedControls({
    normalizedWorkdir,
    queryClient,
    runtimeSettings: runtimeSettingsQuery.data,
    scalingPolicyResponse: scalingPolicyQuery.data,
    selectedGroupId,
    workdirs,
    setDirectiveMessage,
    toUiErrorMessage,
  });
  const approvalFlow = useDashboardApprovalFlow({
    normalizedWorkdir,
    orgChart: orgChartQuery.data,
    queryClient,
    selectedGroupId,
    setDirectiveMessage,
    toUiErrorMessage,
  });
  const runtimeTaskControls = useDashboardRuntimeTaskControls({
    normalizedWorkdir,
    queryClient,
    setDirectiveMessage,
    toUiErrorMessage,
  });
  const stageCoordination = useDashboardStageCoordination({
    activeApprovalItemId: approvalFlow.activeApprovalItemId,
    activityNowMs: runtimeActivity.activityNowMs,
    approveInboxItem: (item) => approvalFlow.createApprovalEventMutation.mutate(item),
    hasChiefTarget,
    isApproving: approvalFlow.createApprovalEventMutation.isPending,
    isSubmitDirectivePending: directiveFlow.submitDirectiveMutation.isPending,
    normalizedWorkdir,
    queryClient,
    runtimeStatus: runtimeStatusQuery.data,
    setDirectiveInstruction: directiveFlow.setDirectiveInstruction,
    setDirectiveMessage,
    submitDirective: directiveFlow.submitDirectiveMutation.mutateAsync,
  });
  const workTasks = useDashboardWorkTasks({
    runtimeSnapshot: stageCoordination.runtimeSnapshot,
    currentSeenReportWorkIds: reportCenter.currentSeenReportWorkIds,
  });
  const commandCenterProps = getDashboardCommandCenterProps({
    advancedControls,
    approvalFlow,
    directiveFlow,
    directiveMessage: runtimeContext.directiveMessage,
    groupOptions: orgChartQuery.data?.groups ?? [],
    hasChiefTarget,
    isRefreshingWorktrees: runtimeWorktreesQuery.isFetching,
    memberScorePolicy,
    normalizedWorkdir,
    onRefreshWorktrees: () => {
      void runtimeWorktreesQuery.refetch();
    },
    openLogTerminal: runtimeContext.overlayPanels.openLogTerminal,
    runtimeActivity,
    runtimeInsights,
    runtimeTaskControls,
    runtimeWorktreeItems,
    selectedGroupId,
    setSelectedChiefGroupId,
    shouldShowAdvancedRecoveryWarning: stageCoordination.shouldShowAdvancedRecoveryWarning,
    stageCoordination,
    workTasks,
    worktreeRootLabel:
      runtimeWorktreesQuery.data?.root || `${normalizedWorkdir}/.agentCompany/worktrees`,
  });

  return {
    commandCenterProps,
    workTasks,
  };
}
