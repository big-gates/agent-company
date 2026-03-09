import { DndContext } from "@dnd-kit/core";
import type { ComponentProps, MouseEventHandler, RefCallback } from "react";

import type { WorkTask } from "@/features/runtime-control/model/runtime-types";
import type { Agent } from "@/features/agent-management/model/types";
import { AgentCharacterCard } from "@/features/agent-management/ui/agent-character-card";
import type {
  ElementSize,
  WindowPosition,
} from "@/shared/state/runtime-shell-store";

type AgentEventSummary = ComponentProps<typeof AgentCharacterCard>["activitySummary"];
type AgentLatestEvent = ComponentProps<typeof AgentCharacterCard>["latestEvent"];

export interface DashboardCanvasLayoutState {
  activeDragId: string | null;
  agentPositions: Record<string, WindowPosition>;
  agentSizes: Record<string, ElementSize>;
  collisionDetection: ComponentProps<typeof DndContext>["collisionDetection"];
  decreaseZoom: () => void;
  handleCanvasMouseDown: MouseEventHandler<HTMLDivElement>;
  handleDragEnd: ComponentProps<typeof DndContext>["onDragEnd"];
  handleDragStart: ComponentProps<typeof DndContext>["onDragStart"];
  increaseZoom: () => void;
  openWindows: Record<string, { logs: string[] } | undefined>;
  pan: WindowPosition;
  resetCanvasView: () => void;
  sensors: ComponentProps<typeof DndContext>["sensors"];
  setCanvasContainerRef: RefCallback<HTMLDivElement>;
  zoom: number;
}

export interface DashboardCanvasOverlayPanels {
  closeAddPanel: () => void;
  closeOrganization: () => void;
  isAddPanelOpen: boolean;
  isOrgPanelOpen: boolean;
  toggleAddPanel: () => void;
  toggleOrganization: () => void;
}

export interface DashboardCanvasReportCenter {
  openReports: (workIds: string[]) => void;
}

export interface DashboardCanvasRuntimeActivity {
  agentEventsMap: Record<string, AgentLatestEvent>;
  agentExecutionSummaryMap: Record<string, AgentEventSummary>;
  branchColorMap: Record<string, string>;
  commandPulses: Array<{ from: string; to: string; id: string }>;
  receivingState: Record<string, boolean>;
  reportingPulses: Array<{ from: string; to: string; id: string }>;
}

export interface DashboardCanvasWorkTasks {
  completedTaskCount: number;
  completedWorkTasks: WorkTask[];
  hasUnreadReports: boolean;
  unreadReportCount: number;
}

export interface UseDashboardCanvasScenePropsParams {
  agents: Agent[];
  canvasLayout: DashboardCanvasLayoutState;
  overlayPanels: DashboardCanvasOverlayPanels;
  reportCenter: DashboardCanvasReportCenter;
  runtimeActivity: DashboardCanvasRuntimeActivity;
  workTasks: DashboardCanvasWorkTasks;
}

export interface DashboardCanvasSceneProps {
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
}
