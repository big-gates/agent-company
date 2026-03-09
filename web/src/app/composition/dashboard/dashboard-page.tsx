import { useLoaderData } from "react-router-dom";

import { DashboardCommandCenterPanel } from "@/app/composition/dashboard/dashboard-command-center-panel";
import { DashboardCanvasScene } from "@/app/composition/dashboard/dashboard-canvas-scene";
import { DashboardPageChrome } from "@/app/composition/dashboard/dashboard-page-chrome";
import { useDashboardPageComposition } from "@/app/composition/dashboard/use-dashboard-page-composition";
import { listAgents } from "@/features/agent-management/api/agents-api";
import { listCommunicationLogs } from "@/features/communication-log/api/logs-api";
import { listGoalCards } from "@/features/goal-board/api/goals-api";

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
  const summary = useLoaderData() as Awaited<ReturnType<typeof dashboardLoader>>;
  const dashboard = useDashboardPageComposition();
  const liveAgentCount = dashboard.agents?.length ?? summary.agentCount;

  return (
    <div style={{ position: "relative", width: "100%", height: "100vh", overflow: "hidden" }}>
      <DashboardPageChrome
        agents={dashboard.agents ?? []}
        issueCount={summary.blockedGoalCount}
        liveAgentCount={liveAgentCount}
        normalizedWorkdir={dashboard.normalizedWorkdir}
        overlayPanels={dashboard.overlayPanels}
        reportCenter={dashboard.reportCenter}
        runtimeActivity={dashboard.runtimeActivity}
        totalTasks={summary.goalCount}
      />

      <DashboardCommandCenterPanel
        advancedControls={dashboard.advancedControls}
        approvalFlow={dashboard.approvalFlow}
        directiveFlow={dashboard.directiveFlow}
        directiveMessage={dashboard.directiveMessage}
        groupOptions={dashboard.groupOptions}
        hasChiefTarget={dashboard.hasChiefTarget}
        isRefreshingWorktrees={dashboard.isRefreshingWorktrees}
        memberScorePolicy={dashboard.memberScorePolicy}
        normalizedWorkdir={dashboard.normalizedWorkdir}
        onRefreshWorktrees={dashboard.onRefreshWorktrees}
        openLogTerminal={dashboard.overlayPanels.openLogTerminal}
        runtimeActivity={dashboard.runtimeActivity}
        runtimeInsights={dashboard.runtimeInsights}
        runtimeTaskControls={dashboard.runtimeTaskControls}
        runtimeWorktreeItems={dashboard.runtimeWorktreeItems}
        selectedGroupId={dashboard.selectedGroupId}
        setSelectedChiefGroupId={dashboard.setSelectedChiefGroupId}
        shouldShowAdvancedRecoveryWarning={dashboard.shouldShowAdvancedRecoveryWarning}
        stageCoordination={dashboard.stageCoordination}
        workTasks={dashboard.workTasks}
        worktreeRootLabel={dashboard.worktreeRootLabel}
      />

      <DashboardCanvasScene {...dashboard.canvasSceneProps} />
    </div>
  );
}
