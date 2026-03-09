import type { QueryClient } from "@tanstack/react-query";
import { useRef, useState } from "react";

import type { Agent } from "@/features/agent-management/model/types";
import { useTerminalStore } from "@/shared/state/runtime-shell-store";
import { useDashboardCanvasAgentMutation } from "./use-dashboard-canvas-agent-mutation";
import { useDashboardCanvasDnd } from "./use-dashboard-canvas-dnd";
import { useDashboardCanvasPersistence } from "./use-dashboard-canvas-persistence";
import { useDashboardCanvasViewport } from "./use-dashboard-canvas-viewport";

type UseDashboardCanvasLayoutParams = {
  normalizedWorkdir: string;
  agents: Agent[] | undefined;
  queryClient: QueryClient;
};

export function useDashboardCanvasLayout({
  normalizedWorkdir,
  agents,
  queryClient,
}: UseDashboardCanvasLayoutParams) {
  const [loadedLayoutWorkdir, setLoadedLayoutWorkdir] = useState("");
  const [activeDragId, setActiveDragId] = useState<string | null>(null);
  const storedPositionIdsRef = useRef<Set<string>>(new Set());
  const layoutFetchSeqRef = useRef(0);
  const canvasRef = useRef<HTMLDivElement>(null);

  const {
    zoom,
    setZoom,
    pan,
    setPan,
    openWindows,
    agentPositions,
    agentSizes,
    updateAgentPosition,
    updateAgentSize,
  } = useTerminalStore();

  const updateMutation = useDashboardCanvasAgentMutation({
    normalizedWorkdir,
    queryClient,
  });

  const {
    collisionDetection,
    handleDragEnd,
    handleDragStart,
    sensors,
    setCanvasContainerRef,
  } = useDashboardCanvasDnd({
    agents,
    onAgentReorder: (args) => updateMutation.mutate(args),
    setActiveDragId,
    setCanvasRef: (node) => {
      canvasRef.current = node;
    },
  });

  useDashboardCanvasPersistence({
    agentPositions,
    agentSizes,
    agents,
    canvasRef,
    layoutFetchSeqRef,
    loadedLayoutWorkdir,
    normalizedWorkdir,
    pan,
    setLoadedLayoutWorkdir,
    setZoom,
    storedPositionIdsRef,
    updateAgentPosition,
    updateAgentSize,
    zoom,
  });

  const {
    decreaseZoom,
    handleCanvasMouseDown,
    increaseZoom,
    resetCanvasView,
  } = useDashboardCanvasViewport({
    canvasRef,
    pan,
    setPan,
    setZoom,
    zoom,
  });

  return {
    activeDragId,
    agentPositions,
    agentSizes,
    collisionDetection,
    decreaseZoom,
    handleCanvasMouseDown,
    handleDragEnd,
    handleDragStart,
    increaseZoom,
    openWindows,
    pan,
    resetCanvasView,
    sensors,
    setCanvasContainerRef,
    zoom,
  };
}
