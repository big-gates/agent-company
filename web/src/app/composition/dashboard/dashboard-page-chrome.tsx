import { DashboardRuntimeOverlays } from "@/app/composition/dashboard/dashboard-runtime-overlays";
import {
  toFriendlyActivityHistoryLabel,
  toFriendlyActivityMemo,
  toFriendlyOrgLevelLabel,
  truncateMessage,
} from "@/app/composition/dashboard/dashboard-runtime-presentation";
import { DashboardAgentActivityRail } from "@/app/composition/dashboard/dashboard-agent-activity-rail";
import { DashboardExecutiveSummaryBar } from "@/app/composition/dashboard/dashboard-executive-summary-bar";
import type { useDashboardOverlayPanels } from "@/app/composition/dashboard/use-dashboard-overlay-panels";
import type { useDashboardReportCenter } from "@/app/composition/dashboard/use-dashboard-report-center";
import type { useDashboardRuntimeActivity } from "@/app/composition/dashboard/use-dashboard-runtime-activity";
import type { Agent } from "@/features/agent-management/model/types";

type OverlayPanelsState = ReturnType<typeof useDashboardOverlayPanels>;
type ReportCenterState = ReturnType<typeof useDashboardReportCenter>;
type RuntimeActivityState = ReturnType<typeof useDashboardRuntimeActivity>;

interface DashboardPageChromeProps {
  agents: Agent[];
  issueCount: number;
  liveAgentCount: number;
  normalizedWorkdir: string;
  overlayPanels: Pick<OverlayPanelsState, "closeLogTerminal" | "isLogTerminalOpen">;
  reportCenter: Pick<
    ReportCenterState,
    | "isReportHubOpen"
    | "markReportWorkIdsAsSeen"
    | "reportHubWorkdir"
    | "reportModalTask"
    | "reportRefetchKey"
    | "reportWorkdirOptions"
    | "setIsReportHubOpen"
    | "setReportHubWorkdir"
    | "setReportModalTask"
  >;
  runtimeActivity: Pick<
    RuntimeActivityState,
    "agentExecutionSnapshots" | "executionStatusCounts"
  >;
  totalTasks: number;
}

export function DashboardPageChrome({
  agents,
  issueCount,
  liveAgentCount,
  normalizedWorkdir,
  overlayPanels,
  reportCenter,
  runtimeActivity,
  totalTasks,
}: DashboardPageChromeProps) {
  return (
    <>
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
        totalTasks={totalTasks}
        issueCount={issueCount}
      />
      <DashboardAgentActivityRail
        agents={agents}
        executionStatusCounts={runtimeActivity.executionStatusCounts}
        snapshots={runtimeActivity.agentExecutionSnapshots}
        formatOrgLevelLabel={toFriendlyOrgLevelLabel}
        formatHistoryLabel={toFriendlyActivityHistoryLabel}
        formatMemo={toFriendlyActivityMemo}
        truncateMessage={truncateMessage}
      />
    </>
  );
}
