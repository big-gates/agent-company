import {
  MouseSensor,
  TouchSensor,
  type CollisionDetection,
  type DragEndEvent,
  type DragStartEvent,
  useDroppable,
  useSensor,
  useSensors,
} from "@dnd-kit/core";
import { useMutation, type QueryClient } from "@tanstack/react-query";
import { useCallback, useRef, useState } from "react";

import {
  resolveCanvasDragMutationArgs,
} from "@/app/composition/dashboard/dashboard-canvas-interaction-helpers";
import { updateAgent } from "@/features/agent-management/api/agents-api";
import type { Agent } from "@/features/agent-management/model/types";
import { queryKeys } from "@/shared/api/query-keys";
import { useTerminalStore } from "@/shared/state/runtime-shell-store";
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

  const sensors = useSensors(
    useSensor(MouseSensor, {
      activationConstraint: {
        distance: 5,
      },
    }),
    useSensor(TouchSensor, {
      activationConstraint: {
        delay: 250,
        tolerance: 5,
      },
    }),
  );

  const { setNodeRef: setCanvasDroppableRef } = useDroppable({
    id: "canvas-background",
    data: { type: "background" },
  });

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

  const updateMutation = useMutation({
    mutationFn: (args: { agentId: string; reportsTo: string | null }) =>
      updateAgent(normalizedWorkdir, args.agentId, { reportsTo: args.reportsTo }),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: queryKeys.agents.list(normalizedWorkdir) });
      void queryClient.invalidateQueries({
        queryKey: queryKeys.runtime.orgChart(normalizedWorkdir),
      });
      void queryClient.invalidateQueries({
        queryKey: ["runtime", "scaling-status", normalizedWorkdir],
      });
    },
  });

  const collisionDetection = useCallback<CollisionDetection>(
    ({ active, droppableContainers, pointerCoordinates }) => {
      if (!pointerCoordinates) {
        return [];
      }

      const backgroundContainer = droppableContainers.find(
        (container) => container.id === "canvas-background",
      );
      const agentContainers = droppableContainers.filter(
        (container) => container.id !== "canvas-background" && container.id !== active.id,
      );

      const collisions = agentContainers
        .map((container) => {
          const rect = container.rect.current;
          if (!rect) {
            return null;
          }

          const isHit =
            pointerCoordinates.x >= rect.left &&
            pointerCoordinates.x <= rect.right &&
            pointerCoordinates.y >= rect.top &&
            pointerCoordinates.y <= rect.bottom;

          return isHit ? { id: container.id } : null;
        })
        .filter(
          (collision): collision is { id: string | number } => collision !== null,
        );

      if (collisions.length > 0) {
        return collisions;
      }

      return backgroundContainer ? [{ id: backgroundContainer.id }] : [];
    },
    [],
  );

  const handleDragStart = useCallback((event: DragStartEvent) => {
    if (event.active.data.current?.type === "org-reorder") {
      setActiveDragId(event.active.data.current.agentId);
    }
  }, []);

  const handleDragEnd = useCallback(
    (event: DragEndEvent) => {
      setActiveDragId(null);
      const mutationArgs = resolveCanvasDragMutationArgs(event, agents);
      if (mutationArgs) {
        updateMutation.mutate(mutationArgs);
      }
    },
    [agents, updateMutation],
  );

  const setCanvasContainerRef = useCallback(
    (node: HTMLDivElement | null) => {
      canvasRef.current = node;
      setCanvasDroppableRef(node);
    },
    [setCanvasDroppableRef],
  );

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
