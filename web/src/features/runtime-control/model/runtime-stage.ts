export const EXECUTION_STAGES = ["PLAN", "WORK", "REVIEW", "COMPOUND"] as const;

export type ExecutionStage = (typeof EXECUTION_STAGES)[number];
export type ExecutionStageStatus = "done" | "current" | "pending";

export type StageTransition = {
  fromStage: string;
  toStage: string;
  transitionKey: string;
};

const COMPLETED_TASK_STATUSES = new Set([
  "done",
  "completed",
  "compound",
  "archived",
  "cycle_end",
  "closed",
  "finished",
  "succeeded",
]);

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
  if (typeof value !== "string") {
    return null;
  }

  const normalized = value.trim().toLowerCase();
  if (["pending", "planning", "draft", "planned"].includes(normalized)) {
    return "PLAN";
  }
  if (["working", "work", "in-progress"].includes(normalized)) {
    return "WORK";
  }
  if (["review", "reviewing"].includes(normalized)) {
    return "REVIEW";
  }
  if (["compound", "compounding"].includes(normalized)) {
    return "COMPOUND";
  }
  if (COMPLETED_TASK_STATUSES.has(normalized)) {
    return "COMPOUND";
  }

  return null;
}

export function isCompletedTaskStatus(value: unknown): boolean {
  if (typeof value !== "string") {
    return false;
  }

  return COMPLETED_TASK_STATUSES.has(value.trim().toLowerCase());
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
