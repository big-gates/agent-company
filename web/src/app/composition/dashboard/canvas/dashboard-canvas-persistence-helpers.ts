import type { Dispatch, MutableRefObject, SetStateAction } from "react";

import {
  buildMissingAgentPositions,
  resolveCanvasWorldCenter,
} from "@/app/composition/dashboard/canvas/dashboard-canvas-layout-helpers";
import type {
  AgentLayout,
  AgentLayoutPoint,
  AgentLayoutSize,
} from "@/features/agent-management/api/agents-api";
import type { Agent } from "@/features/agent-management/model/types";

type AgentPosition = AgentLayoutPoint;
type AgentSize = AgentLayoutSize;

export function resetDashboardCanvasPersistence({
  setLoadedLayoutWorkdir,
  setZoom,
  storedPositionIdsRef,
}: {
  setLoadedLayoutWorkdir: Dispatch<SetStateAction<string>>;
  setZoom: (zoom: number) => void;
  storedPositionIdsRef: MutableRefObject<Set<string>>;
}) {
  setLoadedLayoutWorkdir("");
  storedPositionIdsRef.current = new Set();
  setZoom(1);
}

export function beginDashboardCanvasLayoutRequest({
  layoutFetchSeqRef,
  setLoadedLayoutWorkdir,
  setZoom,
}: {
  layoutFetchSeqRef: MutableRefObject<number>;
  setLoadedLayoutWorkdir: Dispatch<SetStateAction<string>>;
  setZoom: (zoom: number) => void;
}) {
  const requestSeq = layoutFetchSeqRef.current + 1;
  layoutFetchSeqRef.current = requestSeq;
  setLoadedLayoutWorkdir("");
  setZoom(1);
  return requestSeq;
}

export function isDashboardCanvasLayoutRequestCurrent(
  layoutFetchSeqRef: MutableRefObject<number>,
  requestSeq: number,
) {
  return layoutFetchSeqRef.current === requestSeq;
}

export function applyDashboardCanvasLayoutResponse({
  layout,
  storedPositionIdsRef,
  setZoom,
  updateAgentPosition,
  updateAgentSize,
}: {
  layout: AgentLayout;
  storedPositionIdsRef: MutableRefObject<Set<string>>;
  setZoom: (zoom: number) => void;
  updateAgentPosition: (agentId: string, position: AgentPosition) => void;
  updateAgentSize: (agentId: string, size: AgentSize) => void;
}) {
  storedPositionIdsRef.current = new Set(Object.keys(layout.positions));
  if (typeof layout.zoom === "number" && Number.isFinite(layout.zoom)) {
    setZoom(layout.zoom);
  }

  Object.entries(layout.positions).forEach(([agentId, position]) => {
    updateAgentPosition(agentId, position);
  });
  Object.entries(layout.sizes).forEach(([agentId, size]) => {
    updateAgentSize(agentId, size);
  });
}

export function getDashboardCanvasSyncAgents({
  agents,
  loadedLayoutWorkdir,
  normalizedWorkdir,
}: {
  agents: Agent[] | undefined;
  loadedLayoutWorkdir: string;
  normalizedWorkdir: string;
}) {
  if (!normalizedWorkdir || loadedLayoutWorkdir !== normalizedWorkdir || !agents?.length) {
    return null;
  }

  return agents;
}

export function syncMissingDashboardCanvasAgentPositions({
  agentPositions,
  agentSizes,
  agents,
  canvas,
  pan,
  storedPositionIdsRef,
  updateAgentPosition,
  zoom,
}: {
  agentPositions: Record<string, AgentPosition>;
  agentSizes: Record<string, AgentSize>;
  agents: Agent[];
  canvas: HTMLDivElement | null;
  pan: AgentPosition;
  storedPositionIdsRef: MutableRefObject<Set<string>>;
  updateAgentPosition: (agentId: string, position: AgentPosition) => void;
  zoom: number;
}) {
  const { worldCenterX, worldCenterY } = resolveCanvasWorldCenter({
    canvasRect: canvas?.getBoundingClientRect(),
    pan,
    zoom,
  });
  const missingAgentPositions = buildMissingAgentPositions({
    agentPositions,
    agentSizes,
    agents,
    storedPositionIds: storedPositionIdsRef.current,
    worldCenterX,
    worldCenterY,
  });

  missingAgentPositions.forEach(({ agentId, position }) => {
    updateAgentPosition(agentId, position);
  });
}
