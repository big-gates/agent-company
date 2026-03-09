import { DndContext } from "@dnd-kit/core";

import { DashboardCanvasControls } from "@/app/composition/dashboard/canvas/dashboard-canvas-controls";
import {
  DashboardAddAgentPopover,
  DashboardOrganizationPopover,
} from "@/app/composition/dashboard/canvas/dashboard-canvas-popovers";
import type { DashboardCanvasSceneProps } from "@/app/composition/dashboard/canvas/dashboard-canvas-scene-model";
import { DashboardFloatingActions } from "@/app/composition/dashboard/canvas/dashboard-floating-actions";
import { AgentCharacterCard } from "@/features/agent-management/ui/agent-character-card";
import { AgentConnectionMap } from "@/features/agent-management/ui/agent-connection-map";
import { AgentWindow } from "@/features/agent-management/ui/agent-window";

export function DashboardCanvasScene({
  activeDragId,
  agentEventsMap,
  agentExecutionSummaryMap,
  agentPositions,
  agentSizes,
  agents,
  branchColorMap,
  collisionDetection,
  commandPulses,
  completedTaskCount,
  decreaseZoom,
  handleCanvasMouseDown,
  handleDragEnd,
  handleDragStart,
  hasUnreadReports,
  increaseZoom,
  isAddPanelOpen,
  isOrgPanelOpen,
  onCloseAddPanel,
  onCloseOrganization,
  onOpenReports,
  onToggleAddPanel,
  onToggleOrganization,
  openWindows,
  pan,
  receivingState,
  reportingPulses,
  resetCanvasView,
  sensors,
  setCanvasContainerRef,
  unreadReportCount,
  zoom,
}: DashboardCanvasSceneProps) {
  return (
    <div
      className="canvas-container"
      ref={setCanvasContainerRef}
      onMouseDown={handleCanvasMouseDown}
      style={{ width: "100%", height: "100%", position: "absolute", top: 0, left: 0 }}
    >
      <DndContext
        sensors={sensors}
        collisionDetection={collisionDetection}
        onDragStart={handleDragStart}
        onDragEnd={handleDragEnd}
      >
        <div
          className="canvas-content"
          style={{
            transform: `translate(${pan.x}px, ${pan.y}px) scale(${zoom})`,
          }}
        >
          <AgentConnectionMap
            agents={agents}
            positions={agentPositions}
            sizes={agentSizes}
            reportingPulses={reportingPulses}
            commandPulses={commandPulses}
          />

          <div style={{ pointerEvents: "auto", position: "relative", padding: "40px" }}>
            {agents.map((agent) => (
              <AgentCharacterCard
                key={agent.id}
                agent={agent}
                latestEvent={agentEventsMap[agent.id] ?? agentEventsMap[agent.roleName]}
                activitySummary={agentExecutionSummaryMap[agent.id]}
                branchColor={branchColorMap[agent.id]}
                isReceivingReport={receivingState[agent.id]}
              />
            ))}
          </div>

          {agents.map((agent) => (
            <AgentWindow
              key={`window-${agent.id}`}
              agent={agent}
              logs={openWindows[agent.id]?.logs ?? []}
            />
          ))}
        </div>
      </DndContext>

      <DashboardFloatingActions
        completedTaskCount={completedTaskCount}
        hasUnreadReports={hasUnreadReports}
        unreadReportCount={unreadReportCount}
        onOpenReports={onOpenReports}
        onToggleOrganization={onToggleOrganization}
        onToggleAddPanel={onToggleAddPanel}
        addAgentPopover={
          <DashboardAddAgentPopover
            isOpen={isAddPanelOpen}
            onClose={onCloseAddPanel}
          />
        }
        organizationPopover={
          <DashboardOrganizationPopover
            isOpen={isOrgPanelOpen}
            onClose={onCloseOrganization}
          />
        }
      />

      <DashboardCanvasControls
        activeDragId={activeDragId}
        decreaseZoom={decreaseZoom}
        increaseZoom={increaseZoom}
        resetCanvasView={resetCanvasView}
        zoom={zoom}
      />
    </div>
  );
}
