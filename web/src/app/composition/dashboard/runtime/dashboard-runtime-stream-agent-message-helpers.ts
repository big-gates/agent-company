import { ACTIVITY_HISTORY_LIMIT } from "@/app/composition/dashboard/advanced-controls/dashboard-defaults";
import { toAgentActivityEvent } from "@/app/composition/dashboard/runtime/dashboard-runtime-activity-helpers";
import type { DashboardRuntimeStreamMessageContext } from "@/app/composition/dashboard/runtime/dashboard-runtime-stream-message-context";
import type { RuntimeSocketMessage } from "@/features/runtime-control/model/runtime-types";

export function handleRuntimeAgentStreamMessage(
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
