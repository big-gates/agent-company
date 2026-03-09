import type { DashboardRuntimeStreamMessageContext } from "@/app/composition/dashboard/runtime/dashboard-runtime-stream-message-context";
import type { RuntimeSocketMessage } from "@/features/runtime-control/model/runtime-types";
import { queryKeys } from "@/shared/api/query-keys";

export function handleRuntimeSnapshotMessage(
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
