import { useCallback } from "react";

import type {
  DashboardCanvasSceneProps,
  UseDashboardCanvasScenePropsParams,
} from "@/app/composition/dashboard/canvas/dashboard-canvas-scene-model";

export function useDashboardCanvasSceneProps({
  agents,
  canvasLayout,
  overlayPanels,
  reportCenter,
  runtimeActivity,
  workTasks,
}: UseDashboardCanvasScenePropsParams): DashboardCanvasSceneProps {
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
