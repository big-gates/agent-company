export const EXECUTION_STAGES = ["PLAN", "WORK", "REVIEW", "COMPOUND"] as const;

export type ExecutionStage = (typeof EXECUTION_STAGES)[number];
export type ExecutionStageStatus = "done" | "current" | "pending";

export type StageTransition = {
  fromStage: string;
  toStage: string;
  transitionKey: string;
};

type TransitionEventFields = {
  transitionKey?: unknown;
  fromStage?: unknown;
  toStage?: unknown;
  requiresUserApproval?: unknown;
  transition_key?: unknown;
  from_stage?: unknown;
  to_stage?: unknown;
  requires_user_approval?: unknown;
  "transition-key"?: unknown;
  "from-stage"?: unknown;
  "to-stage"?: unknown;
  "requires-user-approval"?: unknown;
};

type TransitionEventFieldPolicy = {
  requireApprovalFlag?: boolean;
};

const PLAN_TASK_STATUSES = new Set(["pending", "planning", "draft", "planned"]);
const WORK_TASK_STATUSES = new Set([
  "working",
  "work",
  "in_progress",
  "inprogress",
  "additional_work",
  "additionalwork",
]);
const REVIEW_TASK_STATUSES = new Set(["review", "reviewing"]);
const COMPOUND_TASK_STATUSES = new Set(["compound", "compounding"]);
const CYCLE_END_COMPLETED_STATUSES = [
  "cycle_end",
  "cycle_ended",
  "cycle_completed",
  "cycle_complete",
  "cycle_done",
  "cycleend",
  "cyclecompleted",
  "cyclecomplete",
  "cycledone",
  "cycle_end_approved",
  "cycle_end_approval_completed",
  "cycle_end_approval_complete",
  "cycle_end_approval_done",
  "cycle_end_final_approved",
  "cycle_end_final_approval_completed",
  "cycle_end_final_approval_complete",
  "cycle_end_final_approval_done",
  "cycle_end_user_approved",
  "cycle_end_approved_by_user",
  "cycle_end_user_final_approved",
  "user_approved_cycle_end",
  "user_final_approved_cycle_end",
  "approved_cycle_end",
  "approvedcycleend",
  "cycleendapproved",
  "cycleapproved",
  "completed_cycle",
  "completedcycle",
  "done_cycle",
  "donecycle",
] as const;
const COMPLETED_TASK_STATUSES = new Set([
  "done",
  "completed",
  "complete",
  "compound",
  "archived",
  ...CYCLE_END_COMPLETED_STATUSES,
  "closed",
  "finished",
  "success",
  "succeeded",
]);
const TRANSITION_STAGE_ALIASES: Record<string, string> = {
  plan: "PLAN",
  work: "WORK",
  review: "REVIEW",
  compound: "COMPOUND",
  ...Object.fromEntries(
    CYCLE_END_COMPLETED_STATUSES.map((status) => [status, "CYCLE_END"] as const),
  ),
  additional_work: "ADDITIONAL_WORK",
  additionalwork: "ADDITIONAL_WORK",
  blocked: "BLOCKED",
};
const CODE_CHANGE_ONLY_POLICY_HINTS = [
  "코드 변경형 작업만 허용",
  "코드 변경형 작업만 진행",
  "코드 변경 작업만 허용",
  "코드 변경만 허용",
  "code-change-only",
  "code change-only",
  "code change only",
] as const;
const CODE_CHANGE_SCOPE_HINTS = [
  "mcp-server/",
  "web/src/",
  "src/",
  ".rs",
  ".ts",
  ".tsx",
  ".js",
  ".py",
  "파일",
  "모듈",
  "함수",
  "테스트",
  "구현",
] as const;
const CODE_CHANGE_ACTION_HINTS = [
  "수정",
  "변경",
  "구현",
  "추가",
  "삭제",
  "개선",
  "리팩토링",
  "보강",
  "patch",
  "fix",
  "update",
  "test",
] as const;
const CODE_CHANGE_NEGATION_HINTS = [
  "코드 변경 없이",
  "코드 수정 없이",
  "수정 없이",
  "변경 없이",
  "수정하지 말",
  "변경하지 말",
  "no code change",
  "no code changes",
  "without code change",
  "without code changes",
  "do not modify",
  "don't modify",
  "readonly",
] as const;
const CODE_CHANGE_SOURCE_FILE_DOD_HINTS = [
  "프로젝트 소스 파일",
  "artifact-only 금지",
  "artifact only 금지",
  "source file",
] as const;
const CODE_CHANGE_ARTIFACT_ONLY_RISK_HINTS = [
  "코드 변경 없이",
  "소스 변경 없이",
  "문서만",
  "보고서만",
  "artifact-only",
  "artifact only",
  "no code change",
  "without code change",
] as const;

type CodeChangeOnlyTaskInput = {
  title?: unknown;
  dod?: unknown;
};

export type CodeChangeOnlyTaskAssessment = {
  policyOnlyRequested: boolean;
  hasConcreteCodeScope: boolean;
  hasSourceFileDod: boolean;
  hasNegatedCodeChangeAction: boolean;
  hasArtifactOnlyRisk: boolean;
  isCompliant: boolean;
};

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

function normalizeTransitionStageName(value: unknown): string | null {
  const normalized = normalizeTaskStatusKey(value);
  if (!normalized) {
    return null;
  }

  return TRANSITION_STAGE_ALIASES[normalized] ?? null;
}

function readTransitionEventField(
  fields: TransitionEventFields,
  keys: string[],
): unknown {
  const record = fields as Record<string, unknown>;
  for (const key of keys) {
    const value = record[key];
    if (value === undefined || value === null) {
      continue;
    }
    if (typeof value === "string" && !value.trim()) {
      // Skip empty placeholders so alternate key variants can still be resolved.
      continue;
    }
    return value;
  }

  return null;
}

function parseTransitionApprovalFlag(value: unknown): boolean | null {
  if (typeof value === "boolean") {
    return value;
  }

  if (typeof value === "number") {
    if (value === 1) {
      return true;
    }
    if (value === 0) {
      return false;
    }
    return null;
  }

  if (typeof value !== "string") {
    return null;
  }

  const normalized = value.trim().toLowerCase();
  if (!normalized) {
    return null;
  }

  if (
    normalized === "true" ||
    normalized === "1" ||
    normalized === "yes" ||
    normalized === "y" ||
    normalized === "on" ||
    normalized === "t"
  ) {
    return true;
  }
  if (
    normalized === "false" ||
    normalized === "0" ||
    normalized === "no" ||
    normalized === "n" ||
    normalized === "off" ||
    normalized === "f"
  ) {
    return false;
  }

  return null;
}

export function buildTransitionKey(fromStage: string, toStage: string) {
  const normalizedFromStage = normalizeTransitionStageName(fromStage);
  const normalizedToStage = normalizeTransitionStageName(toStage);
  if (!normalizedFromStage || !normalizedToStage) {
    return `${fromStage}->${toStage}`;
  }
  return `${normalizedFromStage}->${normalizedToStage}`;
}

export function normalizeTransitionKey(value: unknown): string | null {
  if (typeof value !== "string") {
    return null;
  }

  const compact = value
    .replace(/`/g, "")
    .replace(/\s*(?:->|=>|→)\s*/g, "->")
    .trim();
  if (!compact) {
    return null;
  }

  const parts = compact.split("->");
  if (parts.length !== 2) {
    return null;
  }

  const fromStage = normalizeTransitionStageName(parts[0]);
  const toStage = normalizeTransitionStageName(parts[1]);
  if (!fromStage || !toStage) {
    return null;
  }

  return `${fromStage}->${toStage}`;
}

export function parseTransitionKey(transitionKey: string): StageTransition | null {
  const normalizedTransitionKey = normalizeTransitionKey(transitionKey);
  if (!normalizedTransitionKey) {
    return null;
  }

  const [fromStage, toStage] = normalizedTransitionKey.split("->");
  if (!fromStage || !toStage) {
    return null;
  }

  return {
    fromStage,
    toStage,
    transitionKey: normalizedTransitionKey,
  };
}

export function resolveTransitionFromEventFields(
  fields: TransitionEventFields,
): StageTransition | null {
  const transitionKeyField = readTransitionEventField(fields, [
    "transitionKey",
    "transition_key",
    "transition-key",
  ]);
  const fromStageField = readTransitionEventField(fields, [
    "fromStage",
    "from_stage",
    "from-stage",
  ]);
  const toStageField = readTransitionEventField(fields, [
    "toStage",
    "to_stage",
    "to-stage",
  ]);

  const transitionFromStages =
    fromStageField && toStageField
      ? parseTransitionKey(
          buildTransitionKey(String(fromStageField), String(toStageField)),
        )
      : null;

  if (transitionKeyField) {
    const parsedTransition = parseTransitionKey(String(transitionKeyField));
    if (parsedTransition && transitionFromStages) {
      return parsedTransition.transitionKey === transitionFromStages.transitionKey
        ? parsedTransition
        : transitionFromStages;
    }
    if (parsedTransition) {
      return parsedTransition;
    }
  }

  return transitionFromStages;
}

export function hasRequiredTransitionEventFields(
  fields: TransitionEventFields,
  policy?: TransitionEventFieldPolicy,
): boolean {
  const transitionKeyField = readTransitionEventField(fields, [
    "transitionKey",
    "transition_key",
    "transition-key",
  ]);
  const fromStageField = readTransitionEventField(fields, [
    "fromStage",
    "from_stage",
    "from-stage",
  ]);
  const toStageField = readTransitionEventField(fields, [
    "toStage",
    "to_stage",
    "to-stage",
  ]);

  if (!transitionKeyField || !fromStageField || !toStageField) {
    return false;
  }

  const transitionFromKey = parseTransitionKey(String(transitionKeyField));
  const transitionFromStages = parseTransitionKey(
    buildTransitionKey(String(fromStageField), String(toStageField)),
  );
  if (!transitionFromKey || !transitionFromStages) {
    return false;
  }

  if (policy?.requireApprovalFlag) {
    const requiresUserApprovalField = readTransitionEventField(fields, [
      "requiresUserApproval",
      "requires_user_approval",
      "requires-user-approval",
    ]);
    const normalizedRequiresUserApproval =
      parseTransitionApprovalFlag(requiresUserApprovalField);
    if (normalizedRequiresUserApproval === null) {
      return false;
    }
  }

  return transitionFromKey.transitionKey === transitionFromStages.transitionKey;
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

const TRANSITION_REASON_PATTERNS = [
  /`[^`]+(?:->|=>|→)[^`]+`/g,
  /\b[A-Za-z][A-Za-z0-9_-]*(?:\s+[A-Za-z0-9_-]+){0,2}\s*(?:->|=>|→)\s*[A-Za-z][A-Za-z0-9_-]*(?:\s+[A-Za-z0-9_-]+){0,2}\b/g,
];

export function extractTransitionKeyFromReason(reason: string) {
  for (const pattern of TRANSITION_REASON_PATTERNS) {
    const matches = reason.match(pattern);
    if (!matches) {
      continue;
    }
    for (const candidate of matches) {
      const normalized = normalizeTransitionKey(candidate);
      if (normalized) {
        return normalized;
      }
    }
  }

  return null;
}

export function normalizeExecutionStage(value: unknown): ExecutionStage | null {
  const normalized = normalizeTaskStatusKey(value);
  if (!normalized) {
    return null;
  }

  if (normalized === "additional_work" || normalized === "additionalwork") {
    return "WORK";
  }
  if (COMPLETED_TASK_STATUSES.has(normalized)) {
    return "COMPOUND";
  }

  const normalizedTransitionStage = TRANSITION_STAGE_ALIASES[normalized];
  if (normalizedTransitionStage === "PLAN") {
    return "PLAN";
  }
  if (normalizedTransitionStage === "WORK") {
    return "WORK";
  }
  if (normalizedTransitionStage === "REVIEW") {
    return "REVIEW";
  }
  if (normalizedTransitionStage === "COMPOUND") {
    return "COMPOUND";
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

function normalizeInstructionText(value: unknown): string | null {
  if (typeof value !== "string") {
    return null;
  }

  const normalized = value.trim().toLowerCase().replace(/\s+/g, " ");
  return normalized || null;
}

function compactInstructionText(value: string): string {
  return value.replace(/\s+/g, "");
}

function containsInstructionHint(texts: string[], hints: readonly string[]): boolean {
  for (const text of texts) {
    const compactText = compactInstructionText(text);
    for (const hint of hints) {
      const normalizedHint = hint.toLowerCase();
      if (!normalizedHint) {
        continue;
      }
      if (text.includes(normalizedHint)) {
        return true;
      }
      if (compactText.includes(compactInstructionText(normalizedHint))) {
        return true;
      }
    }
  }

  return false;
}

function collectTaskInstructionTexts(input: CodeChangeOnlyTaskInput): string[] {
  const texts: string[] = [];

  const title = normalizeInstructionText(input.title);
  if (title) {
    texts.push(title);
  }

  if (Array.isArray(input.dod)) {
    for (const line of input.dod) {
      const normalizedLine = normalizeInstructionText(line);
      if (normalizedLine) {
        texts.push(normalizedLine);
      }
    }
  }

  return texts;
}

function hasArtifactOnlyRiskInstruction(texts: string[]): boolean {
  for (const text of texts) {
    if (!containsInstructionHint([text], CODE_CHANGE_ARTIFACT_ONLY_RISK_HINTS)) {
      continue;
    }

    const hasProhibitionQualifier =
      /artifact[- ]only\s*(?:금지|불가|금지됨|prohibit|prohibited|not allowed)/.test(text) ||
      /(?:코드|소스)\s*변경\s*없이\s*(?:금지|불가|하지\s*말)/.test(text) ||
      /(?:without|no)\s+code\s+changes?\s*(?:are|is)?\s*(?:not allowed|prohibited)/.test(text);
    if (!hasProhibitionQualifier) {
      return true;
    }
  }

  return false;
}

export function assessCodeChangeOnlyTask(
  input: CodeChangeOnlyTaskInput,
): CodeChangeOnlyTaskAssessment {
  const texts = collectTaskInstructionTexts(input);
  const policyOnlyRequested = containsInstructionHint(
    texts,
    CODE_CHANGE_ONLY_POLICY_HINTS,
  );
  const hasConcreteCodeScope =
    containsInstructionHint(texts, CODE_CHANGE_SCOPE_HINTS) &&
    containsInstructionHint(texts, CODE_CHANGE_ACTION_HINTS);
  const hasSourceFileDod = containsInstructionHint(
    texts,
    CODE_CHANGE_SOURCE_FILE_DOD_HINTS,
  );
  const hasNegatedCodeChangeAction = containsInstructionHint(
    texts,
    CODE_CHANGE_NEGATION_HINTS,
  );
  const hasArtifactOnlyRisk = hasArtifactOnlyRiskInstruction(texts);
  const isCompliantByPolicy =
    (hasConcreteCodeScope || hasSourceFileDod) &&
    !hasNegatedCodeChangeAction &&
    !hasArtifactOnlyRisk;
  const isCompliant = !policyOnlyRequested || isCompliantByPolicy;

  return {
    policyOnlyRequested,
    hasConcreteCodeScope,
    hasSourceFileDod,
    hasNegatedCodeChangeAction,
    hasArtifactOnlyRisk,
    isCompliant,
  };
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
