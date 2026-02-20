import { create, type StateCreator } from "zustand";
import { immer } from "zustand/middleware/immer";

export function createImmerStore<T extends object>(
  creator: StateCreator<T, [["zustand/immer", never]], []>,
) {
  return create<T>()(immer(creator));
}
