import {
  getRuntimeWorkspaceSettings,
  saveRuntimeWorkspaceSettings,
} from "@/shared/api/runtime-workspace-api";
import { createImmerStore } from "@/shared/state/create-store";

function normalizeWorkdir(value: string) {
  return value.trim();
}

function dedupeWorkdirs(values: string[]) {
  const seen = new Set<string>();
  const next: string[] = [];

  values.forEach((value) => {
    const normalized = normalizeWorkdir(value);
    if (!normalized || seen.has(normalized)) {
      return;
    }

    seen.add(normalized);
    next.push(normalized);
  });

  return next;
}

function normalizeRuntimeState(workdir: string | null | undefined, workdirs: string[]) {
  const normalizedWorkdirs = dedupeWorkdirs(workdirs);
  const active = normalizeWorkdir(workdir ?? "");

  let nextWorkdirs = normalizedWorkdirs;
  if (active && !nextWorkdirs.includes(active)) {
    nextWorkdirs = [active, ...nextWorkdirs];
  }

  return {
    workdir: active || nextWorkdirs[0] || "",
    workdirs: nextWorkdirs,
  };
}

function getErrorMessage(error: unknown) {
  if (error instanceof Error) {
    return error.message;
  }

  return "워크디렉토리 설정 저장에 실패했습니다.";
}

type RuntimeControlState = {
  workdir: string;
  workdirs: string[];
  settingsPath: string;
  settingsLoaded: boolean;
  settingsError: string;
  loadSettings: () => Promise<void>;
  setWorkdir: (workdir: string) => void;
  addWorkdir: (workdir: string) => void;
  removeWorkdir: (workdir: string) => void;
};

export const useRuntimeControlStore = createImmerStore<RuntimeControlState>((set, get) => {
  const persistSettings = async (workdir: string, workdirs: string[]) => {
    try {
      const saved = await saveRuntimeWorkspaceSettings({
        workdir: workdir || null,
        workdirs,
      });

      const normalized = normalizeRuntimeState(saved.workdir, saved.workdirs);
      set((state) => {
        state.workdir = normalized.workdir;
        state.workdirs = normalized.workdirs;
        state.settingsPath = saved.settingsPath;
        state.settingsLoaded = true;
        state.settingsError = "";
      });
    } catch (error) {
      set((state) => {
        state.settingsError = getErrorMessage(error);
      });
    }
  };

  return {
    workdir: "",
    workdirs: [],
    settingsPath: "",
    settingsLoaded: false,
    settingsError: "",
    loadSettings: async () => {
      try {
        const loaded = await getRuntimeWorkspaceSettings();
        const normalized = normalizeRuntimeState(loaded.workdir, loaded.workdirs);

        set((state) => {
          state.workdir = normalized.workdir;
          state.workdirs = normalized.workdirs;
          state.settingsPath = loaded.settingsPath;
          state.settingsLoaded = true;
          state.settingsError = "";
        });
      } catch (error) {
        set((state) => {
          state.settingsLoaded = true;
          state.settingsError = getErrorMessage(error);
        });
      }
    },
    setWorkdir: (workdir) => {
      const normalized = normalizeWorkdir(workdir);
      const current = get();
      const nextWorkdirs = normalized && !current.workdirs.includes(normalized)
        ? [normalized, ...current.workdirs]
        : current.workdirs;

      set((state) => {
        state.workdir = normalized;
        state.workdirs = nextWorkdirs;
        state.settingsError = "";
      });

      void persistSettings(normalized, nextWorkdirs);
    },
    addWorkdir: (workdir) => {
      const normalized = normalizeWorkdir(workdir);
      if (!normalized) {
        return;
      }

      const current = get();
      const nextWorkdirs = [normalized, ...current.workdirs.filter((value) => value !== normalized)];

      set((state) => {
        state.workdir = normalized;
        state.workdirs = nextWorkdirs;
        state.settingsError = "";
      });

      void persistSettings(normalized, nextWorkdirs);
    },
    removeWorkdir: (workdir) => {
      const normalized = normalizeWorkdir(workdir);
      if (!normalized) {
        return;
      }

      const current = get();
      const nextWorkdirs = current.workdirs.filter((value) => value !== normalized);
      const nextWorkdir = current.workdir === normalized ? nextWorkdirs[0] ?? "" : current.workdir;

      set((state) => {
        state.workdir = nextWorkdir;
        state.workdirs = nextWorkdirs;
        state.settingsError = "";
      });

      void persistSettings(nextWorkdir, nextWorkdirs);
    },
  };
});
