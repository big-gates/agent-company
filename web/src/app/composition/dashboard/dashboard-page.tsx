import { useState } from "react";
import { useLoaderData } from "react-router-dom";
import { useQuery, useQueryClient } from "@tanstack/react-query";

import { DashboardCommandCenterPanel } from "@/app/composition/dashboard/dashboard-command-center-panel";
import { DashboardCanvasScene } from "@/app/composition/dashboard/dashboard-canvas-scene";
import { DashboardPageChrome } from "@/app/composition/dashboard/dashboard-page-chrome";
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

  const liveAgentCount = agentsQuery.data?.length ?? summary.agentCount;

  return (
    <div style={{ position: "relative", width: "100%", height: "100vh", overflow: "hidden" }}>
      <DashboardPageChrome
        agents={agentsQuery.data ?? []}
        issueCount={summary.blockedGoalCount}
        liveAgentCount={liveAgentCount}
        normalizedWorkdir={normalizedWorkdir}
        overlayPanels={overlayPanels}
        reportCenter={reportCenter}
        runtimeActivity={runtimeActivity}
        totalTasks={summary.goalCount}
      />

      <DashboardCommandCenterPanel
        advancedControls={advancedControls}
        approvalFlow={approvalFlow}
        directiveFlow={directiveFlow}
        directiveMessage={directiveMessage}
        groupOptions={orgChartQuery.data?.groups ?? []}
        hasChiefTarget={hasChiefTarget}
        isRefreshingWorktrees={runtimeWorktreesQuery.isFetching}
        memberScorePolicy={memberScorePolicy}
        normalizedWorkdir={normalizedWorkdir}
        onRefreshWorktrees={() => {
          void runtimeWorktreesQuery.refetch();
        }}
        openLogTerminal={overlayPanels.openLogTerminal}
        runtimeActivity={runtimeActivity}
        runtimeInsights={runtimeInsights}
        runtimeTaskControls={runtimeTaskControls}
        runtimeWorktreeItems={runtimeWorktreeItems}
        selectedGroupId={selectedGroupId}
        setSelectedChiefGroupId={setSelectedChiefGroupId}
        shouldShowAdvancedRecoveryWarning={stageCoordination.shouldShowAdvancedRecoveryWarning}
        stageCoordination={stageCoordination}
        workTasks={workTasksState}
        worktreeRootLabel={
          runtimeWorktreesQuery.data?.root || `${normalizedWorkdir}/.agentCompany/worktrees`
        }
      />

      <DashboardCanvasScene {...canvasSceneProps} />
    </div>
  );
}
