import {
  handleRuntimeAgentStreamMessage,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-stream-agent-message-helpers";
import {
  handleRuntimeDirectiveMessage,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-stream-directive-message-helpers";
import {
  handleRuntimeLogMessage,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-stream-log-message-helpers";
import type { DashboardRuntimeStreamMessageContext } from "@/app/composition/dashboard/runtime/dashboard-runtime-stream-message-context";
import type { RuntimeSocketMessage } from "@/features/runtime-control/model/runtime-types";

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
