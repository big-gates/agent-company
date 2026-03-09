import {
  resolveSelectedChiefGroupId,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-activity-orchestration";
import type { DashboardRuntimeStreamMessageContext } from "@/app/composition/dashboard/runtime/dashboard-runtime-stream-message-context";
import type { RuntimeSocketMessage } from "@/features/runtime-control/model/runtime-types";
import { queryKeys } from "@/shared/api/query-keys";

export function handleRuntimeOrgChartMessage(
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
