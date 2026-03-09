import {
  parseRuntimeProgressUpdate,
  shouldIncrementReportRefetchKey,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-activity-orchestration";
import type { DashboardRuntimeStreamMessageContext } from "@/app/composition/dashboard/runtime/dashboard-runtime-stream-message-context";
import type { RuntimeSocketMessage } from "@/features/runtime-control/model/runtime-types";

export function handleRuntimeLogMessage(
  parsed: RuntimeSocketMessage,
  context: Pick<
    DashboardRuntimeStreamMessageContext,
    "incrementReportRefetchKey" | "normalizedWorkdir" | "setAgentProgressMap"
  >,
) {
  if (parsed.type !== "runtime:log") {
    return false;
  }

  if (shouldIncrementReportRefetchKey(parsed, context.normalizedWorkdir)) {
    context.incrementReportRefetchKey();
  }

  const progressUpdate = parseRuntimeProgressUpdate(parsed, context.normalizedWorkdir);
  if (progressUpdate) {
    context.setAgentProgressMap((previous) => ({
      ...previous,
      [progressUpdate.workId]: progressUpdate.pct,
    }));
  }

  return true;
}
