import { DndContext, DragOverlay } from "@dnd-kit/core";
import { Suspense, lazy, type ComponentProps, type MouseEventHandler, type RefCallback } from "react";

import { DashboardFloatingActions } from "@/app/composition/dashboard/dashboard-floating-actions";
import type { Agent } from "@/features/agent-management/model/types";
import { AgentCharacterCard } from "@/features/agent-management/ui/agent-character-card";
import { AgentConnectionMap } from "@/features/agent-management/ui/agent-connection-map";
import { AgentWindow } from "@/features/agent-management/ui/agent-window";
import type {
  ElementSize,
  WindowPosition,
} from "@/shared/state/runtime-shell-store";

const AgentCreateFormLazy = lazy(async () => {
  const module = await import("@/features/agent-management/ui/agent-create-form");
  return { default: module.AgentCreateForm };
});

const OrganizationPageLazy = lazy(async () => {
  const module = await import("@/features/organization/routes/organization-page");
  return { default: module.OrganizationPage };
});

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
          isAddPanelOpen ? (
            <section
              className="section-card add-agent-popover"
              style={{
                position: "absolute",
                top: "60px",
                right: "0",
                zIndex: 370,
                width: "400px",
                maxWidth: "calc(100vw - 48px)",
                animation: "fadeIn 0.2s ease-out",
              }}
            >
              <div className="add-agent-popover-header">
                <h3>새 에이전트 생성</h3>
                <button
                  type="button"
                  className="add-agent-popover-close"
                  onClick={onCloseAddPanel}
                >
                  ×
                </button>
              </div>
              <Suspense
                fallback={
                  <p className="ceo-feedback-meta" style={{ margin: "8px 0 0" }}>
                    생성 폼 로딩 중...
                  </p>
                }
              >
                <AgentCreateFormLazy onSuccess={onCloseAddPanel} />
              </Suspense>
            </section>
          ) : null
        }
        organizationPopover={
          isOrgPanelOpen ? (
            <section
              className="section-card"
              style={{
                position: "absolute",
                top: "60px",
                right: "0",
                width: "min(1200px, 95vw)",
                maxHeight: "calc(100vh - 100px)",
                overflowY: "auto",
                overscrollBehavior: "contain",
                zIndex: 380,
                padding: 0,
                animation: "fadeIn 0.2s ease-out",
                boxShadow: "0 20px 60px rgba(0, 0, 0, 0.6)",
                border: "1px solid rgba(255, 255, 255, 0.1)",
              }}
            >
              <div
                style={{
                  position: "sticky",
                  top: 0,
                  right: 0,
                  zIndex: 310,
                  display: "flex",
                  justifyContent: "flex-end",
                  padding: "16px 20px 0 0",
                }}
              >
                <button
                  type="button"
                  className="add-agent-popover-close"
                  onClick={onCloseOrganization}
                >
                  ×
                </button>
              </div>
              <div style={{ marginTop: "-40px" }}>
                <Suspense
                  fallback={
                    <div style={{ padding: "24px", color: "#cbd5f5" }}>
                      조직도를 불러오는 중...
                    </div>
                  }
                >
                  <OrganizationPageLazy />
                </Suspense>
              </div>
            </section>
          ) : null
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
