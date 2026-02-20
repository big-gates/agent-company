import { createImmerStore } from "@/shared/state/create-store";

const STORAGE_KEY = "agentCompany.runtime.workdir";
const DEFAULT_WORKDIR = "/tmp/agent-company-demo";

function loadInitialWorkdir() {
  if (typeof window === "undefined") {
    return DEFAULT_WORKDIR;
  }

  const saved = window.localStorage.getItem(STORAGE_KEY);
  if (!saved) {
    return DEFAULT_WORKDIR;
  }

  return saved;
}

type RuntimeControlState = {
  workdir: string;
  setWorkdir: (workdir: string) => void;
};

export const useRuntimeControlStore = createImmerStore<RuntimeControlState>((set) => ({
  workdir: loadInitialWorkdir(),
  setWorkdir: (workdir) =>
    set((state) => {
      state.workdir = workdir;

      if (typeof window !== "undefined") {
        window.localStorage.setItem(STORAGE_KEY, workdir);
      }
    }),
}));
