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

interface Notification {
  id: string;
  type: string;
  title: string;
  detail: string;
  timestamp: number;
}

interface ExecutionState {
  isRunning: boolean;
  /** taskId → RunningTask */
  runningTasks: Record<string, RunningTask>;
  /** taskId → output lines (transient, not persisted) */
  taskOutputs: Map<string, string[]>;
  /** taskId → stderr lines (transient, not persisted) */
  stderrOutputs: Map<string, string[]>;
  /** taskId → waiting task info */
  waitingTasks: Record<string, { question: string; options: string[]; agentId: string; deptId: string }>;
  recentEvents: WsEvent[];
  /** deptId → "running" | "paused" */
  loopStatuses: Record<string, string>;
  /** Recent impact:detected events (max 10) */
  impactAlerts: WsEvent[];
  /** Notification queue for notification center (max 30) */
  notifications: Notification[];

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
      waitingTasks: {},
      recentEvents: [],
      loopStatuses: {},
      impactAlerts: [],
      notifications: [],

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
              const failNotif: Notification = {
                id: `fail-${event.taskId}`,
                type: "failure",
                title: "Task Failed",
                detail: event.error,
                timestamp: Date.now(),
              };
              const notifications = [failNotif, ...state.notifications].slice(0, 30);
              return {
                runningTasks,
                recentEvents,
                isRunning: stillRunning,
                notifications,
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
              const impactNotif: Notification = {
                id: `impact-${Date.now()}`,
                type: "impact",
                title: "Impact Detected",
                detail: event.description,
                timestamp: Date.now(),
              };
              const notifications = [impactNotif, ...state.notifications].slice(0, 30);
              return { recentEvents, impactAlerts, notifications };
            }
            case "proposal:created": {
              const propNotif: Notification = {
                id: `proposal-${event.proposal.id}`,
                type: "proposal",
                title: "New Proposal",
                detail: event.proposal.title,
                timestamp: Date.now(),
              };
              const notifications = [propNotif, ...state.notifications].slice(0, 30);
              return { recentEvents, notifications };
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
            case "task:waiting_for_input": {
              const runningTasks = { ...state.runningTasks };
              delete runningTasks[event.taskId];
              const waitingTasks = { ...state.waitingTasks };
              waitingTasks[event.taskId] = {
                question: event.question,
                options: event.options ?? [],
                agentId: event.agentId,
                deptId: event.departmentId,
              };
              const waitNotif: Notification = {
                id: `waiting-${event.taskId}`,
                type: "waiting",
                title: "Agent Question",
                detail: event.question,
                timestamp: Date.now(),
              };
              const notifications = [waitNotif, ...state.notifications].slice(0, 30);
              return { runningTasks, waitingTasks, recentEvents, notifications };
            }
            case "task:resumed": {
              const waitingTasks = { ...state.waitingTasks };
              delete waitingTasks[event.taskId];
              return { waitingTasks, recentEvents };
            }
            case "suggestion:new": {
              const notif: Notification = {
                id: `suggestion-${event.suggestion.id}`,
                type: "suggestion",
                title: event.suggestion.auto_executed
                  ? "Auto-Executed"
                  : "New Suggestion",
                detail: event.suggestion.title,
                timestamp: Date.now(),
              };
              const notifications = [notif, ...state.notifications].slice(
                0,
                30,
              );
              return { recentEvents, notifications };
            }
            case "suggestion:auto_executed": {
              const notif: Notification = {
                id: `auto-exec-${event.suggestionId}`,
                type: "auto_execution",
                title: "Suggestion Auto-Executed",
                detail: event.action,
                timestamp: Date.now(),
              };
              const notifications = [notif, ...state.notifications].slice(
                0,
                30,
              );
              return { recentEvents, notifications };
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
          waitingTasks: {},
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
          waitingTasks: state.waitingTasks,
          loopStatuses: state.loopStatuses,
        }) as unknown as ExecutionState,
    },
  ),
);
