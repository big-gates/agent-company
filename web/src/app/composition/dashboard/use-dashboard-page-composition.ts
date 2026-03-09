import { useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";

import { toUiErrorMessage } from "@/app/composition/dashboard/dashboard-runtime-presentation";
import { useDashboardApprovalFlow } from "@/app/composition/dashboard/use-dashboard-approval-flow";
import { useDashboardAdvancedControls } from "@/app/composition/dashboard/use-dashboard-advanced-controls";
import { useDashboardCanvasLayout } from "@/app/composition/dashboard/use-dashboard-canvas-layout";
import { useDashboardCanvasSceneProps } from "@/app/composition/dashboard/use-dashboard-canvas-scene-props";
import { useDashboardDirectiveFlow } from "@/app/composition/dashboard/use-dashboard-directive-flow";
import { useDashboardMemberScorePolicy } from "@/app/composition/dashboard/use-dashboard-member-score-policy";
import { useDashboardOverlayPanels } from "@/app/composition/dashboard/use-dashboard-overlay-panels";
import { useDashboardPageEffects } from "@/app/composition/dashboard/use-dashboard-page-effects";
import { useDashboardReportCenter } from "@/app/composition/dashboard/use-dashboard-report-center";
import { useDashboardRuntimeActivity } from "@/app/composition/dashboard/use-dashboard-runtime-activity";
import { useDashboardRuntimeInsights } from "@/app/composition/dashboard/use-dashboard-runtime-insights";
import { useDashboardRuntimeQueries } from "@/app/composition/dashboard/use-dashboard-runtime-queries";
import { useDashboardRuntimeTaskControls } from "@/app/composition/dashboard/use-dashboard-runtime-task-controls";
import { useDashboardStageCoordination } from "@/app/composition/dashboard/use-dashboard-stage-coordination";
import { useDashboardWorkTasks } from "@/app/composition/dashboard/use-dashboard-work-tasks";
import { listAgents } from "@/features/agent-management/api/agents-api";
import { queryKeys } from "@/shared/api/query-keys";
import { useTerminalStore } from "@/shared/state/runtime-shell-store";
import { useRuntimeControlStore } from "@/shared/state/runtime-workspace-store";

export function useDashboardPageComposition() {
  const queryClient = useQueryClient();
  const { workdir, workdirs } = useRuntimeControlStore();
  const normalizedWorkdir = workdir.trim();
  const [directiveMessage, setDirectiveMessage] = useState("");
  const overlayPanels = useDashboardOverlayPanels({
    normalizedWorkdir,
    queryClient,
  });

  const { registerAgentAliases, agentBusy } = useTerminalStore();

  const agentsQuery = useQuery({
    queryKey: queryKeys.agents.list(normalizedWorkdir || "none"),
    queryFn: () => listAgents(normalizedWorkdir),
    enabled: !!normalizedWorkdir,
  });
  const canvasLayout = useDashboardCanvasLayout({
    normalizedWorkdir,
    agents: agentsQuery.data,
    queryClient,
  });
  const {
    hasChiefTarget,
    orgChartQuery,
    runtimeSettingsQuery,
    runtimeStatusQuery,
    runtimeWorktreeItems,
    runtimeWorktreesQuery,
    scalingPolicyQuery,
    selectedGroupId,
    setSelectedChiefGroupId,
  } = useDashboardRuntimeQueries({
    normalizedWorkdir,
  });
  const reportCenter = useDashboardReportCenter({
    normalizedWorkdir,
    runtimeSettingWorkdirs: runtimeSettingsQuery.data?.workdirs,
    setDirectiveMessage,
    workdirs,
  });
  const runtimeInsights = useDashboardRuntimeInsights({
    normalizedWorkdir,
  });
  const runtimeActivity = useDashboardRuntimeActivity({
    normalizedWorkdir,
    agents: agentsQuery.data,
    agentBusy,
    queryClient,
    incrementReportRefetchKey: reportCenter.incrementReportRefetchKey,
    setDirectiveMessage,
    setSelectedChiefGroupId,
  });
  const directiveFlow = useDashboardDirectiveFlow({
    normalizedWorkdir,
    hasChiefTarget,
    queryClient,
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
  const canvasSceneProps = useDashboardCanvasSceneProps({
    agents: agentsQuery.data ?? [],
    canvasLayout,
    overlayPanels,
    reportCenter,
    runtimeActivity,
    workTasks,
  });

  return {
    advancedControls,
    agents: agentsQuery.data,
    approvalFlow,
    canvasSceneProps,
    directiveFlow,
    directiveMessage,
    groupOptions: orgChartQuery.data?.groups ?? [],
    hasChiefTarget,
    isRefreshingWorktrees: runtimeWorktreesQuery.isFetching,
    memberScorePolicy,
    normalizedWorkdir,
    onRefreshWorktrees: () => {
      void runtimeWorktreesQuery.refetch();
    },
    overlayPanels,
    reportCenter,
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
  };
}
