import { type MouseEventHandler, type RefObject, useCallback, useEffect } from "react";

import {
  type CanvasPan,
  resolveCanvasViewportWheelInteraction,
  startCanvasPanSession,
} from "@/app/composition/dashboard/canvas/dashboard-canvas-viewport-helpers";
import { useDashboardCanvasScrollLock } from "@/app/composition/dashboard/canvas/use-dashboard-canvas-scroll-lock";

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
  useDashboardCanvasScrollLock();

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) {
      return;
    }

    const handleWheel = (event: WheelEvent) => {
      const interaction = resolveCanvasViewportWheelInteraction({
        canvas,
        event,
        pan,
        zoom,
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
      startCanvasPanSession({
        canvas: canvasRef.current,
        event,
        pan,
        setPan,
      });
    },
    [canvasRef, pan, setPan],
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
