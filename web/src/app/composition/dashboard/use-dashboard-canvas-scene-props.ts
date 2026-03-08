import { useCallback, type ComponentProps } from "react";

import { DashboardCanvasScene } from "@/app/composition/dashboard/dashboard-canvas-scene";
import type { useDashboardCanvasLayout } from "@/app/composition/dashboard/use-dashboard-canvas-layout";
import type { useDashboardOverlayPanels } from "@/app/composition/dashboard/use-dashboard-overlay-panels";
import type { useDashboardReportCenter } from "@/app/composition/dashboard/use-dashboard-report-center";
import type { useDashboardRuntimeActivity } from "@/app/composition/dashboard/use-dashboard-runtime-activity";
import type { useDashboardWorkTasks } from "@/app/composition/dashboard/use-dashboard-work-tasks";

type CanvasSceneProps = ComponentProps<typeof DashboardCanvasScene>;
type CanvasLayoutState = ReturnType<typeof useDashboardCanvasLayout>;
type OverlayPanelsState = ReturnType<typeof useDashboardOverlayPanels>;
type ReportCenterState = ReturnType<typeof useDashboardReportCenter>;
type RuntimeActivityState = ReturnType<typeof useDashboardRuntimeActivity>;
type WorkTasksState = ReturnType<typeof useDashboardWorkTasks>;

type UseDashboardCanvasScenePropsParams = {
  agents: CanvasSceneProps["agents"];
  canvasLayout: Pick<
    CanvasLayoutState,
    | "activeDragId"
    | "agentPositions"
    | "agentSizes"
    | "collisionDetection"
    | "decreaseZoom"
    | "handleCanvasMouseDown"
    | "handleDragEnd"
    | "handleDragStart"
    | "increaseZoom"
    | "openWindows"
    | "pan"
    | "resetCanvasView"
    | "sensors"
    | "setCanvasContainerRef"
    | "zoom"
  >;
  overlayPanels: Pick<
    OverlayPanelsState,
    | "closeAddPanel"
    | "closeOrganization"
    | "isAddPanelOpen"
    | "isOrgPanelOpen"
    | "toggleAddPanel"
    | "toggleOrganization"
  >;
  reportCenter: Pick<ReportCenterState, "openReports">;
  runtimeActivity: Pick<
    RuntimeActivityState,
    | "agentEventsMap"
    | "agentExecutionSummaryMap"
    | "branchColorMap"
    | "commandPulses"
    | "receivingState"
    | "reportingPulses"
  >;
  workTasks: Pick<
    WorkTasksState,
    | "completedTaskCount"
    | "completedWorkTasks"
    | "hasUnreadReports"
    | "unreadReportCount"
  >;
};

export function useDashboardCanvasSceneProps({
  agents,
  canvasLayout,
  overlayPanels,
  reportCenter,
  runtimeActivity,
  workTasks,
}: UseDashboardCanvasScenePropsParams): CanvasSceneProps {
  const onOpenReports = useCallback(
    () => reportCenter.openReports(workTasks.completedWorkTasks.map((task) => task.workId)),
    [reportCenter, workTasks.completedWorkTasks],
  );

  return {
    activeDragId: canvasLayout.activeDragId,
    agentEventsMap: runtimeActivity.agentEventsMap,
    agentExecutionSummaryMap: runtimeActivity.agentExecutionSummaryMap,
    agentPositions: canvasLayout.agentPositions,
    agentSizes: canvasLayout.agentSizes,
    agents,
    branchColorMap: runtimeActivity.branchColorMap,
    collisionDetection: canvasLayout.collisionDetection,
    commandPulses: runtimeActivity.commandPulses,
    completedTaskCount: workTasks.completedTaskCount,
    decreaseZoom: canvasLayout.decreaseZoom,
    handleCanvasMouseDown: canvasLayout.handleCanvasMouseDown,
    handleDragEnd: canvasLayout.handleDragEnd,
    handleDragStart: canvasLayout.handleDragStart,
    hasUnreadReports: workTasks.hasUnreadReports,
    increaseZoom: canvasLayout.increaseZoom,
    isAddPanelOpen: overlayPanels.isAddPanelOpen,
    isOrgPanelOpen: overlayPanels.isOrgPanelOpen,
    onCloseAddPanel: overlayPanels.closeAddPanel,
    onCloseOrganization: overlayPanels.closeOrganization,
    onOpenReports,
    onToggleAddPanel: overlayPanels.toggleAddPanel,
    onToggleOrganization: overlayPanels.toggleOrganization,
    openWindows: canvasLayout.openWindows,
    pan: canvasLayout.pan,
    receivingState: runtimeActivity.receivingState,
    reportingPulses: runtimeActivity.reportingPulses,
    resetCanvasView: canvasLayout.resetCanvasView,
    sensors: canvasLayout.sensors,
    setCanvasContainerRef: canvasLayout.setCanvasContainerRef,
    unreadReportCount: workTasks.unreadReportCount,
    zoom: canvasLayout.zoom,
  };
}
