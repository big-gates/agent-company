import { DashboardRuntimeOverlays } from "@/app/composition/dashboard/page/dashboard-runtime-overlays";
import type { DashboardPageChromeProps } from "@/app/composition/dashboard/page/dashboard-page-chrome-model";
import {
  toFriendlyActivityHistoryLabel,
  toFriendlyActivityMemo,
  toFriendlyOrgLevelLabel,
  truncateMessage,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-presentation";
import { DashboardAgentActivityRail } from "@/app/composition/dashboard/page/dashboard-agent-activity-rail";
import { DashboardExecutiveSummaryBar } from "@/app/composition/dashboard/page/dashboard-executive-summary-bar";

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
