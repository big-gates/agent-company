import type { WorkTask } from "@/features/runtime-control/model/runtime-types";
import { isCompletedTaskStatus } from "@/features/runtime-control/model/runtime-stage";

export type TaskStatusMeta = {
  label: string;
  color: string;
  icon: string;
};

export type ExecutionModeMeta = {
  label: string;
  color: string;
};

export function resolveTaskStatusMeta(task: WorkTask): TaskStatusMeta {
  const normalizedTaskStatus = task.status.trim().toLowerCase();
  const isDone = isCompletedTaskStatus(task.status);
  const isPaused = task.status === "paused";
  const isBlocked = normalizedTaskStatus === "blocked";

  if (isDone) {
    return { label: "완료", color: "#4ade80", icon: "✓" };
  }

  if (isPaused) {
    return { label: "정지됨", color: "#94a3b8", icon: "⏸" };
  }

  if (isBlocked) {
    return { label: "차단됨", color: "#f87171", icon: "⛔" };
  }

  if (normalizedTaskStatus === "plan" || normalizedTaskStatus === "planning") {
    return { label: "기획 중", color: "#60a5fa", icon: "🗺" };
  }

  if (normalizedTaskStatus === "work" || normalizedTaskStatus === "working") {
    return { label: "실행 중", color: "#34d399", icon: "⚡" };
  }

  if (normalizedTaskStatus === "review" || normalizedTaskStatus === "reviewing") {
    return { label: "검토 중", color: "#f59e0b", icon: "🔍" };
  }

  if (normalizedTaskStatus === "compound" || normalizedTaskStatus === "compounding") {
    return { label: "통합 중", color: "#a78bfa", icon: "🔗" };
  }

  if (normalizedTaskStatus === "solo_executing") {
    return { label: "Solo 실행", color: "#22d3ee", icon: "⚡" };
  }

  return { label: task.status.toUpperCase(), color: "#94a3b8", icon: "◎" };
}

export function resolveExecutionModeMeta(task: WorkTask): ExecutionModeMeta | null {
  if (task.executionMode === "solo") {
    return { label: "Solo", color: "#22d3ee" };
  }

  if (task.executionMode === "standard") {
    return { label: "Standard", color: "#60a5fa" };
  }

  if (task.executionMode === "full") {
    return { label: "Full", color: "#a78bfa" };
  }

  return null;
}

export function isInProgressTaskStatus(task: WorkTask) {
  const normalizedTaskStatus = task.status.trim().toLowerCase();

  return [
    "working",
    "work",
    "in-progress",
    "reviewing",
    "review",
    "compounding",
    "solo_executing",
  ].includes(normalizedTaskStatus);
}
