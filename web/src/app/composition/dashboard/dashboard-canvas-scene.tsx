import { DndContext, DragOverlay } from "@dnd-kit/core";
import { type ComponentProps, type MouseEventHandler, type RefCallback } from "react";

import {
  DashboardAddAgentPopover,
  DashboardOrganizationPopover,
} from "@/app/composition/dashboard/dashboard-canvas-popovers";
import { DashboardFloatingActions } from "@/app/composition/dashboard/dashboard-floating-actions";
import type { Agent } from "@/features/agent-management/model/types";
import { AgentCharacterCard } from "@/features/agent-management/ui/agent-character-card";
import { AgentConnectionMap } from "@/features/agent-management/ui/agent-connection-map";
import { AgentWindow } from "@/features/agent-management/ui/agent-window";
import type {
  ElementSize,
  WindowPosition,
} from "@/shared/state/runtime-shell-store";

type AgentEventSummary = ComponentProps<typeof AgentCharacterCard>["activitySummary"];
type AgentLatestEvent = ComponentProps<typeof AgentCharacterCard>["latestEvent"];

type DashboardCanvasSceneProps = {
  activeDragId: string | null;
  agentEventsMap: Record<string, AgentLatestEvent>;
  agentExecutionSummaryMap: Record<string, AgentEventSummary>;
  agentPositions: Record<string, WindowPosition>;
  agentSizes: Record<string, ElementSize>;
  agents: Agent[];
  branchColorMap: Record<string, string>;
  collisionDetection: ComponentProps<typeof DndContext>["collisionDetection"];
  commandPulses: Array<{ from: string; to: string; id: string }>;
  completedTaskCount: number;
  decreaseZoom: () => void;
  handleCanvasMouseDown: MouseEventHandler<HTMLDivElement>;
  handleDragEnd: ComponentProps<typeof DndContext>["onDragEnd"];
  handleDragStart: ComponentProps<typeof DndContext>["onDragStart"];
  hasUnreadReports: boolean;
  increaseZoom: () => void;
  isAddPanelOpen: boolean;
  isOrgPanelOpen: boolean;
  onCloseAddPanel: () => void;
  onCloseOrganization: () => void;
  onOpenReports: () => void;
  onToggleAddPanel: () => void;
  onToggleOrganization: () => void;
  openWindows: Record<string, { logs: string[] } | undefined>;
  pan: WindowPosition;
  receivingState: Record<string, boolean>;
  reportingPulses: Array<{ from: string; to: string; id: string }>;
  resetCanvasView: () => void;
  sensors: ComponentProps<typeof DndContext>["sensors"];
  setCanvasContainerRef: RefCallback<HTMLDivElement>;
  unreadReportCount: number;
  zoom: number;
};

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

      <div className="canvas-controls">
        <div className="zoom-indicator">{Math.round(zoom * 100)}%</div>
        <button className="button secondary" style={{ padding: "4px 8px" }} onClick={increaseZoom}>
          +
        </button>
        <button className="button secondary" style={{ padding: "4px 8px" }} onClick={decreaseZoom}>
          -
        </button>
        <button className="button secondary" style={{ padding: "4px 8px" }} onClick={resetCanvasView}>
          초기화
        </button>
      </div>

      <DragOverlay zIndex={9999}>
        {activeDragId ? (
          <div
            style={{
              width: "80px",
              height: "80px",
              borderRadius: "20px",
              background: "rgba(129, 140, 248, 0.5)",
              border: "2px solid #818cf8",
              boxShadow: "0 0 40px rgba(129, 140, 248, 0.8)",
              display: "flex",
              alignItems: "center",
              justifyContent: "center",
              backdropFilter: "blur(12px)",
              cursor: "grabbing",
            }}
          >
            <span style={{ fontSize: "40px" }}>👤</span>
          </div>
        ) : null}
      </DragOverlay>
    </div>
  );
}
