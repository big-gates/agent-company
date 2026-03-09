import type { DragEndEvent } from "@dnd-kit/core";

import { clampZoom } from "@/app/composition/dashboard/advanced-controls/dashboard-defaults";
import type { Agent } from "@/features/agent-management/model/types";

type CanvasPan = { x: number; y: number };

type OrgReorderDragData = {
  type: "org-reorder";
  agentId: string;
};

type CanvasDragMutationArgs = {
  agentId: string;
  reportsTo: string | null;
};

type CanvasWheelInteraction = {
  nextPan: CanvasPan;
  nextZoom: number;
  shouldPreventDefault: boolean;
};

function isOrgReorderDragData(value: unknown): value is OrgReorderDragData {
  if (!value || typeof value !== "object") {
    return false;
  }

  const candidate = value as Partial<OrgReorderDragData>;
  return candidate.type === "org-reorder" && typeof candidate.agentId === "string";
}

export function resolveCanvasDragMutationArgs(
  event: DragEndEvent,
  agents: Agent[] | undefined,
): CanvasDragMutationArgs | null {
  const activeData = event.active.data.current;
  const over = event.over;
  if (!over || !isOrgReorderDragData(activeData)) {
    return null;
  }

  const sourceAgentId = activeData.agentId;
  const targetId = String(over.id);
  if (targetId === "canvas-background") {
    return { agentId: sourceAgentId, reportsTo: null };
  }
  if (sourceAgentId === targetId) {
    return null;
  }

  const sourceAgent = agents?.find((agent) => agent.id === sourceAgentId);
  if (sourceAgent?.reportsTo === targetId) {
    return null;
  }

  return { agentId: sourceAgentId, reportsTo: targetId };
}

export function resolveCanvasWheelInteraction({
  deltaX,
  deltaY,
  metaKey,
  ctrlKey,
  pan,
  pointerX,
  pointerY,
  previousZoom,
}: {
  ctrlKey: boolean;
  deltaX: number;
  deltaY: number;
  metaKey: boolean;
  pan: CanvasPan;
  pointerX: number;
  pointerY: number;
  previousZoom: number;
}): CanvasWheelInteraction | null {
  if (ctrlKey || metaKey) {
    const nextZoom = clampZoom(previousZoom + -deltaY * 0.005);
    if (nextZoom === previousZoom) {
      return null;
    }

    const worldX = (pointerX - pan.x) / previousZoom;
    const worldY = (pointerY - pan.y) / previousZoom;
    return {
      nextPan: {
        x: pointerX - worldX * nextZoom,
        y: pointerY - worldY * nextZoom,
      },
      nextZoom,
      shouldPreventDefault: true,
    };
  }

  return {
    nextPan: { x: pan.x - deltaX, y: pan.y - deltaY },
    nextZoom: previousZoom,
    shouldPreventDefault: false,
  };
}
