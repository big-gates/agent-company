import { create } from "zustand";
import { persist } from "zustand/middleware";
import type { WsEvent } from "@/shared/types/project-types";

interface RunningTask {
  agentId: string;
  deptId: string;
  title: string;
  startedAt: number;        // Date.now() epoch ms
  lastActivityAt: number;   // epoch ms — updated on stdout / task:activity
  lastActivityMessage: string;
}

interface ExecutionState {
  isRunning: boolean;
  /** taskId → RunningTask */
  runningTasks: Record<string, RunningTask>;
  /** taskId → output lines (transient, not persisted) */
  taskOutputs: Map<string, string[]>;
  /** taskId → stderr lines (transient, not persisted) */
  stderrOutputs: Map<string, string[]>;
  recentEvents: WsEvent[];
  /** deptId → "running" | "paused" */
  loopStatuses: Record<string, string>;
  /** Recent impact:detected events (max 10) */
  impactAlerts: WsEvent[];

  handleWsEvent: (event: WsEvent) => void;
  setRunning: (running: boolean) => void;
  clearOutputs: () => void;
  dismissImpact: (index: number) => void;
}

const MAX_OUTPUT_LINES = 200;
const MAX_RECENT_EVENTS = 50;

export const useExecutionStore = create<ExecutionState>()(
  persist(
    (set) => ({
      isRunning: false,
      runningTasks: {},
      taskOutputs: new Map(),
      stderrOutputs: new Map(),
      recentEvents: [],
      loopStatuses: {},
      impactAlerts: [],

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
              const now = Date.now();
              const runningTasks = { ...state.runningTasks };
              runningTasks[event.taskId] = {
                agentId: event.agentId,
                deptId: event.departmentId,
                title: event.title ?? "",
                startedAt: now,
                lastActivityAt: now,
                lastActivityMessage: "",
              };
              return { runningTasks, recentEvents, isRunning: true };
            }
            case "task:completed": {
              const runningTasks = { ...state.runningTasks };
              delete runningTasks[event.taskId];
              const stillRunning = Object.keys(runningTasks).length > 0;
              return {
                runningTasks,
                recentEvents,
                isRunning: stillRunning,
              };
            }
            case "task:failed": {
              const runningTasks = { ...state.runningTasks };
              delete runningTasks[event.taskId];
              const stillRunning = Object.keys(runningTasks).length > 0;
              return {
                runningTasks,
                recentEvents,
                isRunning: stillRunning,
              };
            }
            case "task:cancelled": {
              const runningTasks = { ...state.runningTasks };
              delete runningTasks[event.taskId];
              const stillRunning = Object.keys(runningTasks).length > 0;
              return {
                runningTasks,
                recentEvents,
                isRunning: stillRunning,
              };
            }
            case "agent:stdout": {
              const taskOutputs = new Map(state.taskOutputs);
              const lines = [
                ...(taskOutputs.get(event.taskId) ?? []),
                event.line,
              ];
              if (lines.length > MAX_OUTPUT_LINES) {
                lines.splice(0, lines.length - MAX_OUTPUT_LINES);
              }
              taskOutputs.set(event.taskId, lines);
              // Update lastActivityAt
              const existing = state.runningTasks[event.taskId];
              if (existing) {
                const runningTasks = { ...state.runningTasks };
                runningTasks[event.taskId] = {
                  ...existing,
                  lastActivityAt: Date.now(),
                };
                return { taskOutputs, recentEvents, runningTasks };
              }
              return { taskOutputs, recentEvents };
            }
            case "agent:stderr": {
              const stderrOutputs = new Map(state.stderrOutputs);
              const stderrLines = [
                ...(stderrOutputs.get(event.taskId) ?? []),
                event.line,
              ];
              if (stderrLines.length > MAX_OUTPUT_LINES) {
                stderrLines.splice(0, stderrLines.length - MAX_OUTPUT_LINES);
              }
              stderrOutputs.set(event.taskId, stderrLines);
              const stderrExisting = state.runningTasks[event.taskId];
              if (stderrExisting) {
                const runningTasks = { ...state.runningTasks };
                runningTasks[event.taskId] = {
                  ...stderrExisting,
                  lastActivityAt: Date.now(),
                };
                return { stderrOutputs, recentEvents, runningTasks };
              }
              return { stderrOutputs, recentEvents };
            }
            case "task:retrying": {
              const retryExisting = state.runningTasks[event.taskId];
              if (retryExisting) {
                const runningTasks = { ...state.runningTasks };
                runningTasks[event.taskId] = {
                  ...retryExisting,
                  lastActivityAt: Date.now(),
                  lastActivityMessage: `Retrying (${String(event.retryCount)}/${String(event.maxRetries)})...`,
                };
                return { runningTasks, recentEvents };
              }
              return { recentEvents };
            }
            case "task:activity": {
              const existing2 = state.runningTasks[event.taskId];
              if (existing2) {
                const runningTasks = { ...state.runningTasks };
                runningTasks[event.taskId] = {
                  ...existing2,
                  lastActivityAt: Date.now(),
                  lastActivityMessage: event.message,
                };
                return { runningTasks, recentEvents };
              }
              return { recentEvents };
            }
            case "impact:detected": {
              const impactAlerts = [...state.impactAlerts, event].slice(-10);
              return { recentEvents, impactAlerts };
            }
            case "department:paused": {
              const loopStatuses = { ...state.loopStatuses };
              loopStatuses[event.departmentId] = "paused";
              return { loopStatuses, recentEvents };
            }
            case "department:resumed": {
              const loopStatuses = { ...state.loopStatuses };
              loopStatuses[event.departmentId] = "running";
              return { loopStatuses, recentEvents };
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
          stderrOutputs: new Map(),
          recentEvents: [],
          runningTasks: {},
          isRunning: false,
          loopStatuses: {},
          impactAlerts: [],
        }),

      dismissImpact: (index: number) =>
        set((state) => ({
          impactAlerts: state.impactAlerts.filter((_, i) => i !== index),
        })),
    }),
    {
      name: "execution-store",
      storage: {
        getItem: (name) => {
          const raw = sessionStorage.getItem(name);
          return raw ? JSON.parse(raw) : null;
        },
        setItem: (name, value) => {
          sessionStorage.setItem(name, JSON.stringify(value));
        },
        removeItem: (name) => {
          sessionStorage.removeItem(name);
        },
      },
      // Only persist serializable fields; skip transient Maps and functions
      partialize: (state) =>
        ({
          isRunning: state.isRunning,
          runningTasks: state.runningTasks,
          loopStatuses: state.loopStatuses,
        }) as unknown as ExecutionState,
    },
  ),
);
