import type { ComponentProps, Dispatch, SetStateAction } from "react";

import { DashboardAgentActivityRail } from "@/app/composition/dashboard/page/dashboard-agent-activity-rail";
import type { DashboardReportModalTask } from "@/app/composition/dashboard/page/use-dashboard-reports";
import type { Agent } from "@/features/agent-management/model/types";

export interface DashboardPageOverlayPanels {
  closeLogTerminal: () => void;
  isLogTerminalOpen: boolean;
}

export interface DashboardPageReportCenter {
  isReportHubOpen: boolean;
  markReportWorkIdsAsSeen: (workdir: string, workIds: string[]) => void;
  reportHubWorkdir: string;
  reportModalTask: DashboardReportModalTask | null;
  reportRefetchKey: number;
  reportWorkdirOptions: string[];
  setIsReportHubOpen: Dispatch<SetStateAction<boolean>>;
  setReportHubWorkdir: Dispatch<SetStateAction<string>>;
  setReportModalTask: Dispatch<SetStateAction<DashboardReportModalTask | null>>;
}

export interface DashboardPageRuntimeActivity {
  agentExecutionSnapshots: ComponentProps<typeof DashboardAgentActivityRail>["snapshots"];
  executionStatusCounts: ComponentProps<typeof DashboardAgentActivityRail>["executionStatusCounts"];
}

export interface DashboardPageChromeProps {
  agents: Agent[];
  issueCount: number;
  liveAgentCount: number;
  normalizedWorkdir: string;
  overlayPanels: DashboardPageOverlayPanels;
  reportCenter: DashboardPageReportCenter;
  runtimeActivity: DashboardPageRuntimeActivity;
  totalTasks: number;
}
