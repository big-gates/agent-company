import {
  AgentExecutionSummary,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-execution-snapshot-model";
import {
  buildAgentExecutionDetail,
  resolveAgentExecutionHeadline,
  resolveAgentExecutionUpdatedAgo,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-execution-summary-display-helpers";
import {
  resolveAgentExecutionStatus,
  resolveAgentExecutionStatusColor,
  resolveAgentExecutionStatusLabel,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-execution-status-helpers";
import type { RuntimeEvent } from "@/features/runtime-control/model/runtime-types";

export function buildAgentExecutionSummary({
  activityNowMs,
  busyRequestId,
  latestEvent,
}: {
  activityNowMs: number;
  busyRequestId: string | undefined;
  latestEvent: RuntimeEvent | undefined;
}): AgentExecutionSummary {
  const status = resolveAgentExecutionStatus(activityNowMs, busyRequestId, latestEvent);
  const { detail, workRef } = buildAgentExecutionDetail(busyRequestId, latestEvent);

  return {
    status,
    statusLabel: resolveAgentExecutionStatusLabel(status),
    statusColor: resolveAgentExecutionStatusColor(status),
    headline: resolveAgentExecutionHeadline(busyRequestId, latestEvent),
    detail,
    updatedAgo: resolveAgentExecutionUpdatedAgo(activityNowMs, latestEvent),
    workRef,
  };
}
