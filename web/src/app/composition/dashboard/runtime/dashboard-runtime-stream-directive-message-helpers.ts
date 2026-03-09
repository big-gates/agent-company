import type { DashboardRuntimeStreamMessageContext } from "@/app/composition/dashboard/runtime/dashboard-runtime-stream-message-context";
import type { RuntimeSocketMessage } from "@/features/runtime-control/model/runtime-types";

export function handleRuntimeDirectiveMessage(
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
