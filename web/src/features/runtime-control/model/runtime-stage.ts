export const EXECUTION_STAGES = ["PLAN", "WORK", "REVIEW", "COMPOUND"] as const;

export type ExecutionStage = (typeof EXECUTION_STAGES)[number];
export type ExecutionStageStatus = "done" | "current" | "pending";

export type StageTransition = {
  fromStage: string;
  toStage: string;
  transitionKey: string;
};

const PLAN_TASK_STATUSES = new Set(["pending", "planning", "draft", "planned"]);
const WORK_TASK_STATUSES = new Set(["working", "work", "in_progress", "inprogress"]);
const REVIEW_TASK_STATUSES = new Set(["review", "reviewing"]);
const COMPOUND_TASK_STATUSES = new Set(["compound", "compounding"]);
const COMPLETED_TASK_STATUSES = new Set([
  "done",
  "completed",
  "complete",
  "compound",
  "archived",
  "cycle_end",
  "cycle_ended",
  "cycleend",
  "closed",
  "finished",
  "success",
  "succeeded",
]);

function normalizeTaskStatusKey(value: unknown): string | null {
  if (typeof value !== "string") {
    return null;
  }

  const normalized = value.trim();
  if (!normalized) {
    return null;
  }

  const normalizedKey = normalized
    .replace(/([a-z0-9])([A-Z])/g, "$1_$2")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "_")
    .replace(/^_+|_+$/g, "");

  return normalizedKey || null;
}

export function buildTransitionKey(fromStage: string, toStage: string) {
  return `${fromStage}->${toStage}`;
}

export function parseTransitionKey(transitionKey: string): StageTransition | null {
  const [fromStage, toStage] = transitionKey.split("->");
  if (!fromStage || !toStage) {
    return null;
  }

  return {
    fromStage,
    toStage,
    transitionKey: buildTransitionKey(fromStage, toStage),
  };
}

export function inferDefaultTransition(stage: ExecutionStage): StageTransition | null {
  if (stage === "PLAN") {
    return {
      fromStage: "PLAN",
      toStage: "WORK",
      transitionKey: "PLAN->WORK",
    };
  }
  if (stage === "WORK") {
    return {
      fromStage: "WORK",
      toStage: "REVIEW",
      transitionKey: "WORK->REVIEW",
    };
  }
  if (stage === "REVIEW") {
    return {
      fromStage: "REVIEW",
      toStage: "COMPOUND",
      transitionKey: "REVIEW->COMPOUND",
    };
  }
  if (stage === "COMPOUND") {
    return {
      fromStage: "COMPOUND",
      toStage: "CYCLE_END",
      transitionKey: "COMPOUND->CYCLE_END",
    };
  }

  return null;
}

export function extractTransitionKeyFromReason(reason: string) {
  const matched = reason.toUpperCase().match(/([A-Z_]+->[A-Z_]+)/);
  return matched?.[1] ?? null;
}

export function normalizeExecutionStage(value: unknown): ExecutionStage | null {
  if (typeof value !== "string") {
    return null;
  }

  const normalized = value.trim().toUpperCase();
  if (normalized === "ADDITIONAL_WORK") {
    return "WORK";
  }
  if (normalized === "CYCLE_END") {
    return "COMPOUND";
  }
  if (
    normalized === "PLAN" ||
    normalized === "WORK" ||
    normalized === "REVIEW" ||
    normalized === "COMPOUND"
  ) {
    return normalized;
  }

  return null;
}

export function resolveStageFromTaskStatus(value: unknown): ExecutionStage | null {
  const normalized = normalizeTaskStatusKey(value);
  if (!normalized) {
    return null;
  }

  if (PLAN_TASK_STATUSES.has(normalized)) {
    return "PLAN";
  }
  if (WORK_TASK_STATUSES.has(normalized)) {
    return "WORK";
  }
  if (REVIEW_TASK_STATUSES.has(normalized)) {
    return "REVIEW";
  }
  if (COMPOUND_TASK_STATUSES.has(normalized)) {
    return "COMPOUND";
  }
  if (COMPLETED_TASK_STATUSES.has(normalized)) {
    return "COMPOUND";
  }

  return null;
}

export function isCompletedTaskStatus(value: unknown): boolean {
  const normalized = normalizeTaskStatusKey(value);
  return normalized ? COMPLETED_TASK_STATUSES.has(normalized) : false;
}

export function buildStageProgress(
  currentStage: ExecutionStage | null,
  options?: { completed?: boolean },
): Record<ExecutionStage, ExecutionStageStatus> {
  if (options?.completed) {
    return {
      PLAN: "done",
      WORK: "done",
      REVIEW: "done",
      COMPOUND: "done",
    };
  }

  const fallback: Record<ExecutionStage, ExecutionStageStatus> = {
    PLAN: "pending",
    WORK: "pending",
    REVIEW: "pending",
    COMPOUND: "pending",
  };
  if (!currentStage) {
    return fallback;
  }

  const currentIndex = EXECUTION_STAGES.indexOf(currentStage);
  return {
    PLAN: currentIndex > 0 ? "done" : currentIndex === 0 ? "current" : "pending",
    WORK: currentIndex > 1 ? "done" : currentIndex === 1 ? "current" : "pending",
    REVIEW: currentIndex > 2 ? "done" : currentIndex === 2 ? "current" : "pending",
    COMPOUND: currentIndex > 3 ? "done" : currentIndex === 3 ? "current" : "pending",
  };
}
