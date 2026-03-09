import {
  type Dispatch,
  type MutableRefObject,
  type RefObject,
  type SetStateAction,
  useEffect,
} from "react";

import {
  buildPersistedCanvasLayout,
} from "@/app/composition/dashboard/canvas/dashboard-canvas-layout-helpers";
import {
  applyDashboardCanvasLayoutResponse,
  beginDashboardCanvasLayoutRequest,
  getDashboardCanvasSyncAgents,
  isDashboardCanvasLayoutRequestCurrent,
  resetDashboardCanvasPersistence,
  syncMissingDashboardCanvasAgentPositions,
} from "@/app/composition/dashboard/canvas/dashboard-canvas-persistence-helpers";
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
      resetDashboardCanvasPersistence({
        setLoadedLayoutWorkdir,
        setZoom,
        storedPositionIdsRef,
      });
      return;
    }

    const requestSeq = beginDashboardCanvasLayoutRequest({
      layoutFetchSeqRef,
      setLoadedLayoutWorkdir,
      setZoom,
    });

    void getAgentLayout(normalizedWorkdir)
      .then((layout) => {
        if (!isDashboardCanvasLayoutRequestCurrent(layoutFetchSeqRef, requestSeq)) {
          return;
        }

        applyDashboardCanvasLayoutResponse({
          layout,
          setZoom,
          storedPositionIdsRef,
          updateAgentPosition,
          updateAgentSize,
        });
      })
      .catch(() => {
        if (!isDashboardCanvasLayoutRequestCurrent(layoutFetchSeqRef, requestSeq)) {
          return;
        }

        storedPositionIdsRef.current = new Set();
      })
      .finally(() => {
        if (!isDashboardCanvasLayoutRequestCurrent(layoutFetchSeqRef, requestSeq)) {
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
    const syncAgents = getDashboardCanvasSyncAgents({
      agents,
      loadedLayoutWorkdir,
      normalizedWorkdir,
    });
    if (!syncAgents) {
      return;
    }

    syncMissingDashboardCanvasAgentPositions({
      agentPositions,
      agentSizes,
      agents: syncAgents,
      canvas: canvasRef.current,
      pan,
      storedPositionIdsRef,
      updateAgentPosition,
      zoom,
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
    const syncAgents = getDashboardCanvasSyncAgents({
      agents,
      loadedLayoutWorkdir,
      normalizedWorkdir,
    });
    if (!syncAgents) {
      return;
    }

    const nextLayout = buildPersistedCanvasLayout({
      agentPositions,
      agentSizes,
      agents: syncAgents,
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
