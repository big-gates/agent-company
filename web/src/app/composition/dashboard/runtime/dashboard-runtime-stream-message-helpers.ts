import { handleDashboardRuntimeActivitySocketMessage } from "@/app/composition/dashboard/runtime/dashboard-runtime-stream-activity-message-helpers";
import {
  handleDashboardRuntimeQuerySocketMessage,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-stream-query-message-helpers";
import type { DashboardRuntimeStreamMessageContext } from "@/app/composition/dashboard/runtime/dashboard-runtime-stream-message-context";
import type { RuntimeSocketMessage } from "@/features/runtime-control/model/runtime-types";

export type { DashboardRuntimeStreamMessageContext };

export function handleDashboardRuntimeParsedSocketMessage(
  parsed: RuntimeSocketMessage,
  context: DashboardRuntimeStreamMessageContext,
) {
  return (
    handleDashboardRuntimeQuerySocketMessage(parsed, context) ||
    handleDashboardRuntimeActivitySocketMessage(parsed, context)
  );
}
