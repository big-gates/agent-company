import {
  handleRuntimeOrgChartMessage,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-stream-org-chart-message-helpers";
import {
  handleRuntimeScalingMessage,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-stream-scaling-message-helpers";
import {
  handleRuntimeSnapshotMessage,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-stream-snapshot-message-helpers";
import type { DashboardRuntimeStreamMessageContext } from "@/app/composition/dashboard/runtime/dashboard-runtime-stream-message-context";
import type { RuntimeSocketMessage } from "@/features/runtime-control/model/runtime-types";

export function handleDashboardRuntimeQuerySocketMessage(
  parsed: RuntimeSocketMessage,
  context: DashboardRuntimeStreamMessageContext,
) {
  return (
    handleRuntimeSnapshotMessage(parsed, context) ||
    handleRuntimeOrgChartMessage(parsed, context) ||
    handleRuntimeScalingMessage(parsed, context)
  );
}
