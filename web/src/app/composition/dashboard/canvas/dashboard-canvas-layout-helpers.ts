import {
  CENTER_STACK_OFFSET,
  DEFAULT_AGENT_SIZE,
} from "@/app/composition/dashboard/advanced-controls/dashboard-defaults";
import type { Agent } from "@/features/agent-management/model/types";

type AgentPosition = { x: number; y: number };
type AgentSize = { width: number; height: number };

export function buildPersistedCanvasLayout({
  agentPositions,
  agentSizes,
  agents,
  zoom,
}: {
  agentPositions: Record<string, AgentPosition>;
  agentSizes: Record<string, AgentSize>;
  agents: Agent[];
  zoom: number;
}) {
  const positions: Record<string, AgentPosition> = {};
  const sizes: Record<string, AgentSize> = {};

  agents.forEach((agent) => {
    if (agentPositions[agent.id]) {
      positions[agent.id] = agentPositions[agent.id];
    }

    if (agentSizes[agent.id]) {
      sizes[agent.id] = agentSizes[agent.id];
    }
  });

  return { positions, sizes, zoom };
}

export function resolveCanvasWorldCenter({
  canvasRect,
  pan,
  zoom,
}: {
  canvasRect: DOMRect | undefined;
  pan: AgentPosition;
  zoom: number;
}) {
  const viewportCenterX = canvasRect ? canvasRect.width / 2 : window.innerWidth / 2;
  const viewportCenterY = canvasRect ? canvasRect.height / 2 : window.innerHeight / 2;

  return {
    worldCenterX: (viewportCenterX - pan.x) / zoom,
    worldCenterY: (viewportCenterY - pan.y) / zoom,
  };
}

export function buildMissingAgentPositions({
  agentPositions,
  agentSizes,
  agents,
  storedPositionIds,
  worldCenterX,
  worldCenterY,
}: {
  agentPositions: Record<string, AgentPosition>;
  agentSizes: Record<string, AgentSize>;
  agents: Agent[];
  storedPositionIds: Set<string>;
  worldCenterX: number;
  worldCenterY: number;
}) {
  const nextPositions: Array<{ agentId: string; position: AgentPosition }> = [];
  let missingIndex = 0;

  agents.forEach((agent) => {
    if (storedPositionIds.has(agent.id) || agentPositions[agent.id]) {
      return;
    }

    const size = agentSizes[agent.id] ?? DEFAULT_AGENT_SIZE;
    const offset = missingIndex * CENTER_STACK_OFFSET;
    nextPositions.push({
      agentId: agent.id,
      position: {
        x: worldCenterX - size.width / 2 + offset,
        y: worldCenterY - size.height / 2 + offset,
      },
    });
    missingIndex += 1;
  });

  return nextPositions;
}

export function shouldIgnoreCanvasWheelTarget(target: HTMLElement) {
  return Boolean(target.closest(".section-card") || target.closest(".add-agent-popover"));
}
