import type { DashboardRuntimeStreamMessageContext } from "@/app/composition/dashboard/runtime/dashboard-runtime-stream-message-context";
import type { RuntimeSocketMessage } from "@/features/runtime-control/model/runtime-types";
import { queryKeys } from "@/shared/api/query-keys";

export function handleRuntimeScalingMessage(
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
