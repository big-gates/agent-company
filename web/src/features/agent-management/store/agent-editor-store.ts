import { createImmerStore } from "@/shared/state/create-store";

type AgentEditorState = {
  isPanelOpen: boolean;
  draftName: string;
  setPanelOpen: (open: boolean) => void;
  setDraftName: (name: string) => void;
  reset: () => void;
};

const initialState = {
  isPanelOpen: false,
  draftName: "",
};

export const useAgentEditorStore = createImmerStore<AgentEditorState>((set) => ({
  ...initialState,
  setPanelOpen: (open) =>
    set((state) => {
      state.isPanelOpen = open;
    }),
  setDraftName: (name) =>
    set((state) => {
      state.draftName = name;
    }),
  reset: () =>
    set((state) => {
      state.isPanelOpen = initialState.isPanelOpen;
      state.draftName = initialState.draftName;
    }),
}));
