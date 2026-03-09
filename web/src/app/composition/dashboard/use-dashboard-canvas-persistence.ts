import {
  type Dispatch,
  type MutableRefObject,
  type RefObject,
  type SetStateAction,
  useEffect,
} from "react";

import {
  buildMissingAgentPositions,
  buildPersistedCanvasLayout,
  resolveCanvasWorldCenter,
} from "@/app/composition/dashboard/dashboard-canvas-layout-helpers";
import {
  getAgentLayout,
  saveAgentLayout,
} from "@/features/agent-management/api/agents-api";
import type { Agent } from "@/features/agent-management/model/types";

type AgentPosition = { x: number; y: number };
type AgentSize = { width: number; height: number };

interface UseDashboardCanvasPersistenceParams {
  agentPositions: Record<string, AgentPosition>;
  agentSizes: Record<string, AgentSize>;
  agents: Agent[] | undefined;
  canvasRef: RefObject<HTMLDivElement | null>;
  layoutFetchSeqRef: MutableRefObject<number>;
  loadedLayoutWorkdir: string;
  normalizedWorkdir: string;
  pan: AgentPosition;
  setLoadedLayoutWorkdir: Dispatch<SetStateAction<string>>;
  setZoom: (zoom: number) => void;
  storedPositionIdsRef: MutableRefObject<Set<string>>;
  updateAgentPosition: (agentId: string, position: AgentPosition) => void;
  updateAgentSize: (agentId: string, size: AgentSize) => void;
  zoom: number;
}

export function useDashboardCanvasPersistence({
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
}: UseDashboardCanvasPersistenceParams) {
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
  }, [
    layoutFetchSeqRef,
    normalizedWorkdir,
    setLoadedLayoutWorkdir,
    setZoom,
    storedPositionIdsRef,
    updateAgentPosition,
    updateAgentSize,
  ]);

  useEffect(() => {
    if (!normalizedWorkdir || loadedLayoutWorkdir !== normalizedWorkdir || !agents?.length) {
      return;
    }

    const { worldCenterX, worldCenterY } = resolveCanvasWorldCenter({
      canvasRect: canvasRef.current?.getBoundingClientRect(),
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
  }, [
    agentPositions,
    agentSizes,
    agents,
    canvasRef,
    loadedLayoutWorkdir,
    normalizedWorkdir,
    pan,
    storedPositionIdsRef,
    updateAgentPosition,
    zoom,
  ]);

  useEffect(() => {
    if (!normalizedWorkdir || loadedLayoutWorkdir !== normalizedWorkdir || !agents?.length) {
      return;
    }

    const nextLayout = buildPersistedCanvasLayout({
      agentPositions,
      agentSizes,
      agents,
      zoom,
    });

    const timeout = window.setTimeout(() => {
      void saveAgentLayout(normalizedWorkdir, nextLayout).catch(() => {
        // no-op
      });
    }, 150);

    return () => {
      window.clearTimeout(timeout);
    };
  }, [
    agentPositions,
    agentSizes,
    agents,
    loadedLayoutWorkdir,
    normalizedWorkdir,
    zoom,
  ]);
}
