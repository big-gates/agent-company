import { useState } from "react";
import { useQueryClient } from "@tanstack/react-query";

import { useDashboardCanvasSceneProps } from "@/app/composition/dashboard/canvas/use-dashboard-canvas-scene-props";
import { useDashboardPageCommandCenter } from "@/app/composition/dashboard/page/use-dashboard-page-command-center";
import { useDashboardPageRuntimeContext } from "@/app/composition/dashboard/page/use-dashboard-page-runtime-context";
import { useRuntimeControlStore } from "@/shared/state/runtime-workspace-store";

export function useDashboardPageComposition() {
  const queryClient = useQueryClient();
  const { workdir, workdirs } = useRuntimeControlStore();
  const normalizedWorkdir = workdir.trim();
  const [directiveMessage, setDirectiveMessage] = useState("");
  const runtimeContext = useDashboardPageRuntimeContext({
    directiveMessage,
    normalizedWorkdir,
    queryClient,
    setDirectiveMessage,
    workdirs,
  });
  const { commandCenterProps, workTasks } = useDashboardPageCommandCenter({
    normalizedWorkdir,
    queryClient,
    runtimeContext,
    setDirectiveMessage,
    workdirs,
  });
  const canvasSceneProps = useDashboardCanvasSceneProps({
    agents: runtimeContext.agentsQuery.data ?? [],
    canvasLayout: runtimeContext.canvasLayout,
    overlayPanels: runtimeContext.overlayPanels,
    reportCenter: runtimeContext.reportCenter,
    runtimeActivity: runtimeContext.runtimeActivity,
    workTasks,
  });

  return {
    agents: runtimeContext.agentsQuery.data,
    canvasSceneProps,
    commandCenterProps,
    normalizedWorkdir,
    overlayPanels: runtimeContext.overlayPanels,
    reportCenter: runtimeContext.reportCenter,
    runtimeActivity: runtimeContext.runtimeActivity,
  };
}
