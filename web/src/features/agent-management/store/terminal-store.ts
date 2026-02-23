import { createImmerStore } from "@/shared/state/create-store";

export type WindowPosition = { x: number; y: number };
export type ElementSize = { width: number; height: number };

type AgentTerminalState = {
  logs: string[];
  isOpen: boolean;
  position: WindowPosition;
  size: ElementSize;
};

type SpatialCanvasState = {
  zoom: number;
  pan: WindowPosition;
  openWindows: Record<string, AgentTerminalState>;
  agentAliasToId: Record<string, string>;
  agentBusy: Record<string, string>;
  agentPositions: Record<string, WindowPosition>;
  agentSizes: Record<string, ElementSize>;
  runtimeControlPosition: WindowPosition;
  runtimeControlSize: ElementSize;
  isSidebarOpen: boolean;
  /** 모든 에이전트 출력을 시간순으로 모은 통합 로그 (최대 GLOBAL_LOG_LIMIT 줄) */
  globalLogs: string[];

  // Actions
  toggleWindow: (agentId: string, initialPos?: WindowPosition) => void;
  updatePosition: (agentId: string, position: WindowPosition) => void;
  updateSize: (agentId: string, size: ElementSize) => void;
  updateAgentPosition: (agentId: string, position: WindowPosition) => void;
  updateAgentSize: (agentId: string, size: ElementSize) => void;
  updateRuntimeControlPosition: (position: WindowPosition) => void;
  updateRuntimeControlSize: (size: ElementSize) => void;
  toggleSidebar: () => void;
  registerAgentAliases: (agentId: string, aliases: string[]) => void;
  setAgentBusy: (agentId: string, requestId: string) => void;
  clearAgentBusy: (agentId: string) => void;
  appendLog: (agentId: string, content: string) => void;
  clearGlobalLogs: () => void;
  setZoom: (zoom: number) => void;
  setPan: (pan: WindowPosition) => void;
  closeWindow: (agentId: string) => void;
};

function normalizeAlias(value: string) {
  return value.trim().toLowerCase();
}

const GLOBAL_LOG_LIMIT = 3000;

export const useTerminalStore = createImmerStore<SpatialCanvasState>((set) => ({
  zoom: 1,
  pan: { x: 0, y: 0 },
  openWindows: {},
  agentAliasToId: {},
  agentBusy: {},
  agentPositions: {},
  agentSizes: {},
  runtimeControlPosition: { x: 40, y: 250 },
  runtimeControlSize: { width: 400, height: 350 },
  isSidebarOpen: true,
  globalLogs: [],

  toggleWindow: (agentId, initialPos = { x: 100, y: 100 }) => set((state) => {
    if (state.openWindows[agentId]) {
      state.openWindows[agentId].isOpen = !state.openWindows[agentId].isOpen;
    } else {
      state.openWindows[agentId] = {
        logs: [],
        isOpen: true,
        position: initialPos,
        size: { width: 400, height: 450 },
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

  updateSize: (agentId, size) => set((state) => {
    if (state.openWindows[agentId]) {
      state.openWindows[agentId].size = size;
    }
  }),

  updateAgentPosition: (agentId, position) => set((state) => {
    state.agentPositions[agentId] = position;
  }),

  updateAgentSize: (agentId, size) => set((state) => {
    state.agentSizes[agentId] = size;
  }),

  updateRuntimeControlPosition: (position) => set((state) => {
    state.runtimeControlPosition = position;
  }),

  updateRuntimeControlSize: (size) => set((state) => {
    state.runtimeControlSize = size;
  }),

  toggleSidebar: () => set((state) => {
    state.isSidebarOpen = !state.isSidebarOpen;
  }),

  registerAgentAliases: (agentId, aliases) => set((state) => {
    const normalizedAgentId = agentId.trim();
    if (!normalizedAgentId) {
      return;
    }

    const allAliases = [normalizedAgentId, ...aliases];
    allAliases.forEach((alias) => {
      const normalized = normalizeAlias(alias);
      if (!normalized) {
        return;
      }

      state.agentAliasToId[normalized] = normalizedAgentId;
    });
  }),

  setAgentBusy: (agentId, requestId) => set((state) => {
    const normalizedAgentId = agentId.trim();
    const normalizedRequestId = requestId.trim();
    if (!normalizedAgentId || !normalizedRequestId) {
      return;
    }

    state.agentBusy[normalizedAgentId] = normalizedRequestId;
  }),

  clearAgentBusy: (agentId) => set((state) => {
    const normalizedAgentId = agentId.trim();
    if (!normalizedAgentId) {
      return;
    }

    delete state.agentBusy[normalizedAgentId];
  }),

  appendLog: (agentId, content) => set((state) => {
    const normalizedInput = agentId.trim();
    const canonicalAgentId =
      state.agentAliasToId[normalizeAlias(normalizedInput)] ?? normalizedInput;

    if (!state.openWindows[canonicalAgentId]) {
      state.openWindows[canonicalAgentId] = {
        logs: [],
        isOpen: false,
        position: { x: 100, y: 100 },
        size: { width: 400, height: 450 }
      };
    }
    state.openWindows[canonicalAgentId].logs.push(content);
    if (state.openWindows[canonicalAgentId].logs.length > 500) {
      state.openWindows[canonicalAgentId].logs.shift();
    }

    // 통합 로그에도 추가
    state.globalLogs.push(content);
    if (state.globalLogs.length > GLOBAL_LOG_LIMIT) {
      state.globalLogs.shift();
    }
  }),

  clearGlobalLogs: () => set((state) => {
    state.globalLogs = [];
  }),

  setZoom: (zoom) => set((state) => {
    state.zoom = Math.max(0.1, Math.min(3, zoom));
  }),

  setPan: (pan) => set((state) => {
    state.pan = pan;
  }),
}));
