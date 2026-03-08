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
import { type MouseEventHandler, useCallback, useEffect, useRef, useState } from "react";

import {
  CENTER_STACK_OFFSET,
  clampZoom,
  DEFAULT_AGENT_SIZE,
} from "@/app/composition/dashboard/dashboard-defaults";
import {
  getAgentLayout,
  saveAgentLayout,
  updateAgent,
} from "@/features/agent-management/api/agents-api";
import type { Agent } from "@/features/agent-management/model/types";
import { queryKeys } from "@/shared/api/query-keys";
import { useTerminalStore } from "@/shared/state/runtime-shell-store";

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
      const { active, over } = event;

      if (!over || !active.data.current || active.data.current.type !== "org-reorder") {
        return;
      }

      const sourceAgentId = active.data.current.agentId;
      const targetId = over.id as string;

      if (targetId === "canvas-background") {
        updateMutation.mutate({ agentId: sourceAgentId, reportsTo: null });
        return;
      }

      if (sourceAgentId !== targetId) {
        const sourceAgent = agents?.find((agent) => agent.id === sourceAgentId);
        if (sourceAgent?.reportsTo === targetId) {
          return;
        }

        updateMutation.mutate({ agentId: sourceAgentId, reportsTo: targetId });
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

  useEffect(() => {
    if (!normalizedWorkdir) {
      setLoadedLayoutWorkdir("");
      storedPositionIdsRef.current = new Set();
      setZoom(1);
      return;
    }

    const requestSeq = layoutFetchSeqRef.current + 1;
    layoutFetchSeqRef.current = requestSeq;
    setLoadedLayoutWorkdir("");
    setZoom(1);

    void getAgentLayout(normalizedWorkdir)
      .then((layout) => {
        if (layoutFetchSeqRef.current !== requestSeq) {
          return;
        }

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
      })
      .catch(() => {
        if (layoutFetchSeqRef.current !== requestSeq) {
          return;
        }

        storedPositionIdsRef.current = new Set();
      })
      .finally(() => {
        if (layoutFetchSeqRef.current !== requestSeq) {
          return;
        }

        setLoadedLayoutWorkdir(normalizedWorkdir);
      });
  }, [normalizedWorkdir, setZoom, updateAgentPosition, updateAgentSize]);

  useEffect(() => {
    if (!normalizedWorkdir || loadedLayoutWorkdir !== normalizedWorkdir) {
      return;
    }

    if (!agents?.length) {
      return;
    }

    const rect = canvasRef.current?.getBoundingClientRect();
    const viewportCenterX = rect ? rect.width / 2 : window.innerWidth / 2;
    const viewportCenterY = rect ? rect.height / 2 : window.innerHeight / 2;
    const worldCenterX = (viewportCenterX - pan.x) / zoom;
    const worldCenterY = (viewportCenterY - pan.y) / zoom;

    let missingIndex = 0;
    agents.forEach((agent) => {
      if (storedPositionIdsRef.current.has(agent.id) || agentPositions[agent.id]) {
        return;
      }

      const size = agentSizes[agent.id] ?? DEFAULT_AGENT_SIZE;
      const offset = missingIndex * CENTER_STACK_OFFSET;
      updateAgentPosition(agent.id, {
        x: worldCenterX - size.width / 2 + offset,
        y: worldCenterY - size.height / 2 + offset,
      });
      missingIndex += 1;
    });
  }, [
    agentPositions,
    agentSizes,
    agents,
    loadedLayoutWorkdir,
    normalizedWorkdir,
    pan.x,
    pan.y,
    zoom,
    updateAgentPosition,
  ]);

  useEffect(() => {
    if (!normalizedWorkdir || loadedLayoutWorkdir !== normalizedWorkdir || !agents?.length) {
      return;
    }

    const positions: Record<string, { x: number; y: number }> = {};
    const sizes: Record<string, { width: number; height: number }> = {};

    agents.forEach((agent) => {
      if (agentPositions[agent.id]) {
        positions[agent.id] = agentPositions[agent.id];
      }

      if (agentSizes[agent.id]) {
        sizes[agent.id] = agentSizes[agent.id];
      }
    });

    const timeout = window.setTimeout(() => {
      void saveAgentLayout(normalizedWorkdir, {
        positions,
        sizes,
        zoom,
      }).catch(() => {
        // no-op
      });
    }, 150);

    return () => {
      window.clearTimeout(timeout);
    };
  }, [
    normalizedWorkdir,
    loadedLayoutWorkdir,
    agents,
    agentPositions,
    agentSizes,
    zoom,
  ]);

  useEffect(() => {
    const prevBodyOverflow = document.body.style.overflow;
    const prevHtmlOverflow = document.documentElement.style.overflow;
    const prevBodyOverscroll = document.body.style.overscrollBehavior;

    document.body.style.overflow = "hidden";
    document.documentElement.style.overflow = "hidden";
    document.body.style.overscrollBehavior = "none";

    return () => {
      document.body.style.overflow = prevBodyOverflow;
      document.documentElement.style.overflow = prevHtmlOverflow;
      document.body.style.overscrollBehavior = prevBodyOverscroll;
    };
  }, []);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) {
      return;
    }

    const handleWheel = (event: WheelEvent) => {
      const target = event.target as HTMLElement;
      if (target.closest(".section-card") || target.closest(".add-agent-popover")) {
        return;
      }

      if (event.ctrlKey || event.metaKey) {
        event.preventDefault();
        const rect = canvas.getBoundingClientRect();
        const pointerX = event.clientX - rect.left;
        const pointerY = event.clientY - rect.top;
        const previousZoom = zoom;
        const nextZoom = clampZoom(previousZoom + -event.deltaY * 0.005);

        if (nextZoom === previousZoom) {
          return;
        }

        const worldX = (pointerX - pan.x) / previousZoom;
        const worldY = (pointerY - pan.y) / previousZoom;
        setZoom(nextZoom);
        setPan({
          x: pointerX - worldX * nextZoom,
          y: pointerY - worldY * nextZoom,
        });
        return;
      }

      setPan({ x: pan.x - event.deltaX, y: pan.y - event.deltaY });
    };

    canvas.addEventListener("wheel", handleWheel, { passive: false });
    return () => {
      canvas.removeEventListener("wheel", handleWheel);
    };
  }, [zoom, pan, setPan, setZoom]);

  const handleCanvasMouseDown = useCallback<MouseEventHandler<HTMLDivElement>>(
    (event) => {
      if (event.target !== canvasRef.current) {
        return;
      }

      const startX = event.clientX - pan.x;
      const startY = event.clientY - pan.y;

      const handleMouseMove = (moveEvent: MouseEvent) => {
        setPan({ x: moveEvent.clientX - startX, y: moveEvent.clientY - startY });
      };

      const handleMouseUp = () => {
        document.removeEventListener("mousemove", handleMouseMove);
        document.removeEventListener("mouseup", handleMouseUp);
      };

      document.addEventListener("mousemove", handleMouseMove);
      document.addEventListener("mouseup", handleMouseUp);
    },
    [pan.x, pan.y, setPan],
  );

  const increaseZoom = useCallback(() => {
    setZoom(zoom + 0.1);
  }, [zoom, setZoom]);

  const decreaseZoom = useCallback(() => {
    setZoom(zoom - 0.1);
  }, [zoom, setZoom]);

  const resetCanvasView = useCallback(() => {
    setZoom(1);
    setPan({ x: 0, y: 0 });
  }, [setPan, setZoom]);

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
