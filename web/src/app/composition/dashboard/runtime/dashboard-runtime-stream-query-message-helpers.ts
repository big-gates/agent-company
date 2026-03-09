import {
  resolveSelectedChiefGroupId,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-activity-orchestration";
import type { DashboardRuntimeStreamMessageContext } from "@/app/composition/dashboard/runtime/dashboard-runtime-stream-message-context";
import type { RuntimeSocketMessage } from "@/features/runtime-control/model/runtime-types";
import { queryKeys } from "@/shared/api/query-keys";

function handleRuntimeSnapshotMessage(
  parsed: RuntimeSocketMessage,
  context: Pick<DashboardRuntimeStreamMessageContext, "queryClient">,
) {
  if (parsed.type !== "runtime:snapshot" || !parsed.payload.workdir) {
    return false;
  }

  context.queryClient.setQueryData(
    queryKeys.runtime.status(parsed.payload.workdir),
    parsed.payload,
  );
  return true;
}

function handleRuntimeOrgChartMessage(
  parsed: RuntimeSocketMessage,
  context: Pick<
    DashboardRuntimeStreamMessageContext,
    "queryClient" | "setSelectedChiefGroupId"
  >,
) {
  if (parsed.type !== "runtime:org_chart") {
    return false;
  }

  context.queryClient.setQueryData(
    queryKeys.runtime.orgChart(parsed.payload.workdir),
    parsed.payload,
  );
  context.setSelectedChiefGroupId((previous) =>
    resolveSelectedChiefGroupId(parsed.payload.groups, previous),
  );
  void context.queryClient.invalidateQueries({
    queryKey: ["runtime", "scaling-status", parsed.payload.workdir],
  });
  void context.queryClient.invalidateQueries({
    queryKey: queryKeys.agents.list(parsed.payload.workdir),
  });
  return true;
}

function handleRuntimeScalingMessage(
  parsed: RuntimeSocketMessage,
  context: Pick<
    DashboardRuntimeStreamMessageContext,
    "normalizedWorkdir" | "queryClient"
  >,
) {
  if (parsed.type !== "runtime:scaling" || parsed.payload.workdir !== context.normalizedWorkdir) {
    return false;
  }

  context.queryClient.setQueryData(
    queryKeys.runtime.scalingStatus(
      context.normalizedWorkdir,
      parsed.payload.chiefGroupId,
    ),
    parsed.payload.status,
  );
  void context.queryClient.invalidateQueries({
    queryKey: queryKeys.agents.list(context.normalizedWorkdir),
  });
  void context.queryClient.invalidateQueries({
    queryKey: queryKeys.runtime.orgChart(context.normalizedWorkdir),
  });
  return true;
}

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
