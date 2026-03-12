import { create } from "zustand";
import type { WsEvent } from "@/shared/types/project-types";

interface RunningTask {
  agentId: string;
  deptId: string;
  title: string;
}

interface ExecutionState {
  isRunning: boolean;
  runningTasks: Map<string, RunningTask>;
  taskOutputs: Map<string, string[]>;
  recentEvents: WsEvent[];

  handleWsEvent: (event: WsEvent) => void;
  setRunning: (running: boolean) => void;
  clearOutputs: () => void;
}

const MAX_OUTPUT_LINES = 200;
const MAX_RECENT_EVENTS = 50;

export const useExecutionStore = create<ExecutionState>((set) => ({
  isRunning: false,
  runningTasks: new Map(),
  taskOutputs: new Map(),
  recentEvents: [],

  handleWsEvent: (event: WsEvent) => {
    set((state) => {
      const recentEvents = [event, ...state.recentEvents].slice(
        0,
        MAX_RECENT_EVENTS,
      );

      switch (event.type) {
        case "execution:started": {
          return { isRunning: true, recentEvents };
        }
        case "task:started": {
          const runningTasks = new Map(state.runningTasks);
          runningTasks.set(event.taskId, {
            agentId: event.agentId,
            deptId: event.departmentId,
            title: event.title ?? "",
          });
          return { runningTasks, recentEvents, isRunning: true };
        }
        case "task:completed": {
          const runningTasks = new Map(state.runningTasks);
          runningTasks.delete(event.taskId);
          return {
            runningTasks,
            recentEvents,
            isRunning: runningTasks.size > 0,
          };
        }
        case "task:failed": {
          const runningTasks = new Map(state.runningTasks);
          runningTasks.delete(event.taskId);
          return {
            runningTasks,
            recentEvents,
            isRunning: runningTasks.size > 0,
          };
        }
        case "agent:stdout": {
          const taskOutputs = new Map(state.taskOutputs);
          const lines = [...(taskOutputs.get(event.taskId) ?? []), event.line];
          if (lines.length > MAX_OUTPUT_LINES) {
            lines.splice(0, lines.length - MAX_OUTPUT_LINES);
          }
          taskOutputs.set(event.taskId, lines);
          return { taskOutputs, recentEvents };
        }
        default:
          return { recentEvents };
      }
    });
  },

  setRunning: (running: boolean) => set({ isRunning: running }),

  clearOutputs: () =>
    set({
      taskOutputs: new Map(),
      recentEvents: [],
      runningTasks: new Map(),
      isRunning: false,
    }),
}));
