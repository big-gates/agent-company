import { type MouseEventHandler, type RefObject, useCallback, useEffect } from "react";

import { shouldIgnoreCanvasWheelTarget } from "@/app/composition/dashboard/dashboard-canvas-layout-helpers";
import { resolveCanvasWheelInteraction } from "@/app/composition/dashboard/dashboard-canvas-interaction-helpers";

type CanvasPan = {
  x: number;
  y: number;
};

interface UseDashboardCanvasViewportParams {
  canvasRef: RefObject<HTMLDivElement | null>;
  pan: CanvasPan;
  setPan: (pan: CanvasPan) => void;
  setZoom: (zoom: number) => void;
  zoom: number;
}

export function useDashboardCanvasViewport({
  canvasRef,
  pan,
  setPan,
  setZoom,
  zoom,
}: UseDashboardCanvasViewportParams) {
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
      if (shouldIgnoreCanvasWheelTarget(target)) {
        return;
      }

      const rect = canvas.getBoundingClientRect();
      const interaction = resolveCanvasWheelInteraction({
        ctrlKey: event.ctrlKey,
        deltaX: event.deltaX,
        deltaY: event.deltaY,
        metaKey: event.metaKey,
        pan,
        pointerX: event.clientX - rect.left,
        pointerY: event.clientY - rect.top,
        previousZoom: zoom,
      });
      if (!interaction) {
        return;
      }

      if (interaction.shouldPreventDefault) {
        event.preventDefault();
      }
      if (interaction.nextZoom !== zoom) {
        setZoom(interaction.nextZoom);
      }
      setPan(interaction.nextPan);
    };

    canvas.addEventListener("wheel", handleWheel, { passive: false });
    return () => {
      canvas.removeEventListener("wheel", handleWheel);
    };
  }, [canvasRef, pan, setPan, setZoom, zoom]);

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
    [canvasRef, pan.x, pan.y, setPan],
  );

  const increaseZoom = useCallback(() => {
    setZoom(zoom + 0.1);
  }, [setZoom, zoom]);

  const decreaseZoom = useCallback(() => {
    setZoom(zoom - 0.1);
  }, [setZoom, zoom]);

  const resetCanvasView = useCallback(() => {
    setZoom(1);
    setPan({ x: 0, y: 0 });
  }, [setPan, setZoom]);

  return {
    decreaseZoom,
    handleCanvasMouseDown,
    increaseZoom,
    resetCanvasView,
  };
}
