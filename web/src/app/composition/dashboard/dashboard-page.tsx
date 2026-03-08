import { useState } from "react";
import { useLoaderData } from "react-router-dom";
import { useQuery, useQueryClient } from "@tanstack/react-query";

import {
  DashboardCommandCenter,
} from "@/app/composition/dashboard/dashboard-command-center";
import { getDashboardCommandCenterProps } from "@/app/composition/dashboard/dashboard-command-center-props";
import { DashboardCanvasScene } from "@/app/composition/dashboard/dashboard-canvas-scene";
import { DashboardRuntimeOverlays } from "@/app/composition/dashboard/dashboard-runtime-overlays";
import {
  toFriendlyActivityHistoryLabel,
  toFriendlyActivityMemo,
  toFriendlyOrgLevelLabel,
  toUiErrorMessage,
  truncateMessage,
} from "@/app/composition/dashboard/dashboard-runtime-presentation";
import { DashboardAgentActivityRail } from "@/app/composition/dashboard/dashboard-agent-activity-rail";
import { DashboardExecutiveSummaryBar } from "@/app/composition/dashboard/dashboard-executive-summary-bar";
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
import { useDashboardStageCoordination } from "@/app/composition/dashboard/use-dashboard-stage-coordination";
import { useDashboardRuntimeTaskControls } from "@/app/composition/dashboard/use-dashboard-runtime-task-controls";
import { useDashboardWorkTasks } from "@/app/composition/dashboard/use-dashboard-work-tasks";
import {
  listAgents,
} from "@/features/agent-management/api/agents-api";
import { listCommunicationLogs } from "@/features/communication-log/api/logs-api";
import { listGoalCards } from "@/features/goal-board/api/goals-api";
import { queryKeys } from "@/shared/api/query-keys";
import { useTerminalStore } from "@/shared/state/runtime-shell-store";
import { useRuntimeControlStore } from "@/shared/state/runtime-workspace-store";

export async function dashboardLoader() {
  const [agents, logs, goals] = await Promise.all([
    listAgents(),
    listCommunicationLogs(),
    listGoalCards(),
  ]);

  return {
    agentCount: agents.length,
    logCount: logs.length,
    goalCount: goals.length,
    blockedGoalCount: goals.filter((goal) => goal.status === "blocked").length,
  };
}

export function DashboardPage() {
  const queryClient = useQueryClient();
  const summary = useLoaderData() as Awaited<ReturnType<typeof dashboardLoader>>;
  const { workdir, workdirs } = useRuntimeControlStore();
  const normalizedWorkdir = workdir.trim();
  const [directiveMessage, setDirectiveMessage] = useState("");
  const overlayPanels = useDashboardOverlayPanels({
    normalizedWorkdir,
    queryClient,
  });

  // Spatial State
  const {
    registerAgentAliases,
    agentBusy,
  } = useTerminalStore();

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

  const workTasksState = useDashboardWorkTasks({
    runtimeSnapshot: stageCoordination.runtimeSnapshot,
    currentSeenReportWorkIds: reportCenter.currentSeenReportWorkIds,
  });
  const canvasSceneProps = useDashboardCanvasSceneProps({
    agents: agentsQuery.data ?? [],
    canvasLayout,
    overlayPanels,
    reportCenter,
    runtimeActivity,
    workTasks: workTasksState,
  });
  const commandCenterProps = getDashboardCommandCenterProps({
    advancedControls,
    approvalFlow,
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
    openLogTerminal: overlayPanels.openLogTerminal,
    runtimeActivity,
    runtimeInsights,
    runtimeTaskControls,
    runtimeWorktreeItems,
    selectedGroupId,
    setSelectedChiefGroupId,
    shouldShowAdvancedRecoveryWarning: stageCoordination.shouldShowAdvancedRecoveryWarning,
    stageCoordination,
    workTasks: workTasksState,
    worktreeRootLabel:
      runtimeWorktreesQuery.data?.root || `${normalizedWorkdir}/.agentCompany/worktrees`,
  });

  const liveAgentCount = agentsQuery.data?.length ?? summary.agentCount;

  return (
    <div style={{ position: "relative", width: "100%", height: "100vh", overflow: "hidden" }}>
      <DashboardRuntimeOverlays
        isLogTerminalOpen={overlayPanels.isLogTerminalOpen}
        isReportHubOpen={reportCenter.isReportHubOpen}
        markReportWorkIdsAsSeen={reportCenter.markReportWorkIdsAsSeen}
        normalizedWorkdir={normalizedWorkdir}
        onCloseLogTerminal={overlayPanels.closeLogTerminal}
        reportHubWorkdir={reportCenter.reportHubWorkdir}
        reportModalTask={reportCenter.reportModalTask}
        reportRefetchKey={reportCenter.reportRefetchKey}
        reportWorkdirOptions={reportCenter.reportWorkdirOptions}
        setIsReportHubOpen={reportCenter.setIsReportHubOpen}
        setReportHubWorkdir={reportCenter.setReportHubWorkdir}
        setReportModalTask={reportCenter.setReportModalTask}
      />
      <DashboardExecutiveSummaryBar
        liveAgentCount={liveAgentCount}
        totalTasks={summary.goalCount}
        issueCount={summary.blockedGoalCount}
      />
      <DashboardAgentActivityRail
        agents={agentsQuery.data ?? []}
        executionStatusCounts={runtimeActivity.executionStatusCounts}
        snapshots={runtimeActivity.agentExecutionSnapshots}
        formatOrgLevelLabel={toFriendlyOrgLevelLabel}
        formatHistoryLabel={toFriendlyActivityHistoryLabel}
        formatMemo={toFriendlyActivityMemo}
        truncateMessage={truncateMessage}
      />

      <DashboardCommandCenter {...commandCenterProps} />

      <DashboardCanvasScene {...canvasSceneProps} />
    </div>
  );
}
