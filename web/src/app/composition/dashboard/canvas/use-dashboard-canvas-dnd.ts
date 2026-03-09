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
import { useCallback } from "react";

import { resolveCanvasDragMutationArgs } from "@/app/composition/dashboard/canvas/dashboard-canvas-interaction-helpers";
import type { Agent } from "@/features/agent-management/model/types";

interface UseDashboardCanvasDndParams {
  agents: Agent[] | undefined;
  onAgentReorder: (args: { agentId: string; reportsTo: string | null }) => void;
  setActiveDragId: (agentId: string | null) => void;
  setCanvasRef: (node: HTMLDivElement | null) => void;
}

export function useDashboardCanvasDnd({
  agents,
  onAgentReorder,
  setActiveDragId,
  setCanvasRef,
}: UseDashboardCanvasDndParams) {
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

  const handleDragStart = useCallback(
    (event: DragStartEvent) => {
      if (event.active.data.current?.type === "org-reorder") {
        setActiveDragId(event.active.data.current.agentId);
      }
    },
    [setActiveDragId],
  );

  const handleDragEnd = useCallback(
    (event: DragEndEvent) => {
      setActiveDragId(null);
      const mutationArgs = resolveCanvasDragMutationArgs(event, agents);
      if (mutationArgs) {
        onAgentReorder(mutationArgs);
      }
    },
    [agents, onAgentReorder, setActiveDragId],
  );

  const setCanvasContainerRef = useCallback(
    (node: HTMLDivElement | null) => {
      setCanvasRef(node);
      setCanvasDroppableRef(node);
    },
    [setCanvasDroppableRef, setCanvasRef],
  );

  return {
    collisionDetection,
    handleDragEnd,
    handleDragStart,
    sensors,
    setCanvasContainerRef,
  };
}
