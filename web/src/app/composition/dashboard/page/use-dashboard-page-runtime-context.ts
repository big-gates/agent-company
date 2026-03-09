import { useQuery, type QueryClient } from "@tanstack/react-query";

import { useDashboardCanvasLayout } from "@/app/composition/dashboard/canvas/use-dashboard-canvas-layout";
import { useDashboardOverlayPanels } from "@/app/composition/dashboard/page/use-dashboard-overlay-panels";
import { useDashboardReportCenter } from "@/app/composition/dashboard/page/use-dashboard-report-center";
import { useDashboardRuntimeActivity } from "@/app/composition/dashboard/runtime/use-dashboard-runtime-activity";
import { useDashboardRuntimeInsights } from "@/app/composition/dashboard/insights/use-dashboard-runtime-insights";
import { useDashboardRuntimeQueries } from "@/app/composition/dashboard/runtime/use-dashboard-runtime-queries";
import { listAgents } from "@/features/agent-management/api/agents-api";
import { queryKeys } from "@/shared/api/query-keys";
import { useTerminalStore } from "@/shared/state/runtime-shell-store";

interface UseDashboardPageRuntimeContextParams {
  directiveMessage: string;
  normalizedWorkdir: string;
  queryClient: QueryClient;
  setDirectiveMessage: (message: string) => void;
  workdirs: string[];
}

export function useDashboardPageRuntimeContext({
  directiveMessage,
  normalizedWorkdir,
  queryClient,
  setDirectiveMessage,
  workdirs,
}: UseDashboardPageRuntimeContextParams) {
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
  const runtimeQueries = useDashboardRuntimeQueries({
    normalizedWorkdir,
  });
  const reportCenter = useDashboardReportCenter({
    normalizedWorkdir,
    runtimeSettingWorkdirs: runtimeQueries.runtimeSettingsQuery.data?.workdirs,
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
    setSelectedChiefGroupId: runtimeQueries.setSelectedChiefGroupId,
  });

  return {
    agentsQuery,
    canvasLayout,
    directiveMessage,
    overlayPanels,
    registerAgentAliases,
    reportCenter,
    runtimeActivity,
    runtimeInsights,
    ...runtimeQueries,
  };
}
