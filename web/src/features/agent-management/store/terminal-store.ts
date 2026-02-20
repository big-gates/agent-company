import { createImmerStore } from "@/shared/state/create-store";

type TerminalState = {
  isOpen: boolean;
  activeAgentId: string | null;
  logs: Record<string, string[]>;
  openTerminal: (agentId: string) => void;
  closeTerminal: () => void;
  appendLog: (agentId: string, content: string) => void;
  clearLog: (agentId: string) => void;
};

export const useTerminalStore = createImmerStore<TerminalState>((set) => ({
  isOpen: false,
  activeAgentId: null,
  logs: {},
  openTerminal: (agentId) => set((state) => {
    state.isOpen = true;
    state.activeAgentId = agentId;
  }),
  closeTerminal: () => set((state) => {
    state.isOpen = false;
    state.activeAgentId = null;
  }),
  appendLog: (agentId, content) => set((state) => {
    if (!state.logs[agentId]) state.logs[agentId] = [];
    state.logs[agentId].push(content);
    // 최대 500줄 유지
    if (state.logs[agentId].length > 500) state.logs[agentId].shift();
  }),
  clearLog: (agentId) => set((state) => {
    state.logs[agentId] = [];
  }),
}));
