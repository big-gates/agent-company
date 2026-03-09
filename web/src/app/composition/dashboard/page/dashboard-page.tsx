import { useLoaderData } from "react-router-dom";

import { DashboardCommandCenter } from "@/app/composition/dashboard/command-center/dashboard-command-center";
import { DashboardCanvasScene } from "@/app/composition/dashboard/canvas/dashboard-canvas-scene";
import type { DashboardPageSummary } from "@/app/composition/dashboard/page/dashboard-loader";
import { DashboardPageChrome } from "@/app/composition/dashboard/page/dashboard-page-chrome";
import { useDashboardPageComposition } from "@/app/composition/dashboard/page/use-dashboard-page-composition";

export function DashboardPage() {
  const summary = useLoaderData() as DashboardPageSummary;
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

      <DashboardCommandCenter {...dashboard.commandCenterProps} />

      <DashboardCanvasScene {...dashboard.canvasSceneProps} />
    </div>
  );
}
