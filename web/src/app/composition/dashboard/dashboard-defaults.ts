import type { RuntimeExecutionSettings, RuntimeScalingPolicy } from "@/features/runtime-control/model/runtime-types";
import type { ElementSize } from "@/shared/state/runtime-shell-store";

export const MIN_ZOOM = 0.1;
export const MAX_ZOOM = 3;
export const DEFAULT_AGENT_SIZE: ElementSize = { width: 453, height: 553 };
export const CENTER_STACK_OFFSET = 24;
export const ACTIVITY_RECENT_MS = 45_000;
export const ACTIVITY_HISTORY_LIMIT = 5;
export const SCALING_FEED_LIMIT = 18;
export const TASK_LIST_INITIAL_VISIBLE_COUNT = 5;

export const DEFAULT_SCALING_POLICY: RuntimeScalingPolicy = {
  minMembers: 0,
  maxMembers: 6,
  targetThroughputPerMember: 2,
  evaluationIntervalSec: 60,
  cooldownSec: 600,
};

export const DEFAULT_EXECUTION_SETTINGS: RuntimeExecutionSettings = {
  cliTimeoutMs: 3_600_000,
  baseBranch: "main",
  directiveAutoApprove: false,
  codexExtraArgs: "",
  claudeExtraArgs: "",
  geminiExtraArgs: "",
};

export function clampZoom(value: number) {
  return Math.max(MIN_ZOOM, Math.min(MAX_ZOOM, value));
}
