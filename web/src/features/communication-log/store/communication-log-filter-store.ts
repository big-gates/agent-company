import { createImmerStore } from "@/shared/state/create-store";

type LogFilterLevel = "all" | "info" | "warning" | "error";

type CommunicationLogFilterState = {
  keyword: string;
  level: LogFilterLevel;
  setKeyword: (value: string) => void;
  setLevel: (value: LogFilterLevel) => void;
  reset: () => void;
};

export const useCommunicationLogFilterStore =
  createImmerStore<CommunicationLogFilterState>((set) => ({
    keyword: "",
    level: "all",
    setKeyword: (value) =>
      set((state) => {
        state.keyword = value;
      }),
    setLevel: (value) =>
      set((state) => {
        state.level = value;
      }),
    reset: () =>
      set((state) => {
        state.keyword = "";
        state.level = "all";
      }),
  }));
