import { ACTIVITY_HISTORY_LIMIT } from "@/app/composition/dashboard/advanced-controls/dashboard-defaults";
import { toAgentActivityEvent } from "@/app/composition/dashboard/runtime/dashboard-runtime-activity-helpers";
import {
  parseRuntimeProgressUpdate,
  shouldIncrementReportRefetchKey,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-activity-orchestration";
import type { DashboardRuntimeStreamMessageContext } from "@/app/composition/dashboard/runtime/dashboard-runtime-stream-message-context";
import type { RuntimeSocketMessage } from "@/features/runtime-control/model/runtime-types";

function handleRuntimeAgentStreamMessage(
  parsed: RuntimeSocketMessage,
  context: Pick<
    DashboardRuntimeStreamMessageContext,
    "setAgentActivityHistoryMap" | "setAgentActivityMap"
  >,
) {
  if (parsed.type !== "runtime:agent_stream") {
    return false;
  }

  const activityEvent = toAgentActivityEvent(parsed);
  context.setAgentActivityMap((previous) => ({
    ...previous,
    [parsed.payload.agent]: activityEvent,
  }));
  context.setAgentActivityHistoryMap((previous) => {
    const history = previous[parsed.payload.agent] ?? [];
    return {
      ...previous,
      [parsed.payload.agent]: [activityEvent, ...history].slice(0, ACTIVITY_HISTORY_LIMIT),
    };
  });
  return true;
}

function handleRuntimeDirectiveMessage(
  parsed: RuntimeSocketMessage,
  context: Pick<
    DashboardRuntimeStreamMessageContext,
    "normalizedWorkdir" | "setDirectiveMessage"
  >,
) {
  if (parsed.type !== "runtime:directive" || parsed.payload.workdir !== context.normalizedWorkdir) {
    return false;
  }

  context.setDirectiveMessage(`[${parsed.payload.status}] ${parsed.payload.message}`);
  return true;
}

function handleRuntimeLogMessage(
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

export function handleDashboardRuntimeActivitySocketMessage(
  parsed: RuntimeSocketMessage,
  context: DashboardRuntimeStreamMessageContext,
) {
  return (
    handleRuntimeAgentStreamMessage(parsed, context) ||
    handleRuntimeDirectiveMessage(parsed, context) ||
    handleRuntimeLogMessage(parsed, context)
  );
}
