import type { MouseEvent as ReactMouseEvent } from "react";

import { resolveCanvasWheelInteraction } from "@/app/composition/dashboard/canvas/dashboard-canvas-interaction-helpers";
import { shouldIgnoreCanvasWheelTarget } from "@/app/composition/dashboard/canvas/dashboard-canvas-layout-helpers";
import type { WindowPosition } from "@/shared/state/runtime-shell-store";

export type CanvasPan = WindowPosition;

export function resolveCanvasViewportWheelInteraction({
  canvas,
  event,
  pan,
  zoom,
}: {
  canvas: HTMLDivElement;
  event: WheelEvent;
  pan: CanvasPan;
  zoom: number;
}) {
  const target = event.target;
  if (!(target instanceof HTMLElement) || shouldIgnoreCanvasWheelTarget(target)) {
    return null;
  }

  const rect = canvas.getBoundingClientRect();
  return resolveCanvasWheelInteraction({
    ctrlKey: event.ctrlKey,
    deltaX: event.deltaX,
    deltaY: event.deltaY,
    metaKey: event.metaKey,
    pan,
    pointerX: event.clientX - rect.left,
    pointerY: event.clientY - rect.top,
    previousZoom: zoom,
  });
}

export function startCanvasPanSession({
  canvas,
  event,
  pan,
  setPan,
}: {
  canvas: HTMLDivElement | null;
  event: ReactMouseEvent<HTMLDivElement>;
  pan: CanvasPan;
  setPan: (pan: CanvasPan) => void;
}) {
  if (event.target !== canvas) {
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
}
