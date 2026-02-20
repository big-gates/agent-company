import { createImmerStore } from "@/shared/state/create-store";

export type WindowPosition = { x: number; y: number };

type AgentTerminalState = {
  logs: string[];
  isOpen: boolean;
  position: WindowPosition;
};

type SpatialCanvasState = {
  zoom: number;
  pan: WindowPosition;
  openWindows: Record<string, AgentTerminalState>;
  
  // Actions
  toggleWindow: (agentId: string, initialPos?: WindowPosition) => void;
  updatePosition: (agentId: string, position: WindowPosition) => void;
  appendLog: (agentId: string, content: string) => void;
  setZoom: (zoom: number) => void;
  setPan: (pan: WindowPosition) => void;
  closeWindow: (agentId: string) => void;
};

export const useTerminalStore = createImmerStore<SpatialCanvasState>((set) => ({
  zoom: 1,
  pan: { x: 0, y: 0 },
  openWindows: {},

  toggleWindow: (agentId, initialPos = { x: 100, y: 100 }) => set((state) => {
    if (state.openWindows[agentId]) {
      state.openWindows[agentId].isOpen = !state.openWindows[agentId].isOpen;
    } else {
      state.openWindows[agentId] = {
        logs: [],
        isOpen: true,
        position: initialPos,
      };
    }
  }),

  closeWindow: (agentId) => set((state) => {
    if (state.openWindows[agentId]) {
      state.openWindows[agentId].isOpen = false;
    }
  }),

  updatePosition: (agentId, position) => set((state) => {
    if (state.openWindows[agentId]) {
      state.openWindows[agentId].position = position;
    }
  }),

  appendLog: (agentId, content) => set((state) => {
    if (!state.openWindows[agentId]) {
      state.openWindows[agentId] = { logs: [], isOpen: false, position: { x: 100, y: 100 } };
    }
    state.openWindows[agentId].logs.push(content);
    if (state.openWindows[agentId].logs.length > 500) state.openWindows[agentId].logs.shift();
  }),

  setZoom: (zoom) => set((state) => {
    state.zoom = Math.max(0.2, Math.min(2, zoom));
  }),

  setPan: (pan) => set((state) => {
    state.pan = pan;
  }),
}));
