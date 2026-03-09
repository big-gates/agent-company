import { useEffect, useMemo } from "react";

import { buildRuntimeSubscriptionMessage } from "@/app/composition/dashboard/runtime/dashboard-runtime-activity-orchestration";
import { buildDashboardRuntimeStreamMessageContext } from "@/app/composition/dashboard/runtime/dashboard-runtime-stream-context-builders";
import { handleDashboardRuntimeSocketMessage } from "@/app/composition/dashboard/runtime/dashboard-runtime-stream-helpers";
import type { DashboardRuntimeStreamParams } from "@/app/composition/dashboard/runtime/dashboard-runtime-stream-model";
import { getRuntimeWebSocketUrl } from "@/features/runtime-control/api/runtime-api";

export function useDashboardRuntimeSocketConnection(
  params: DashboardRuntimeStreamParams,
) {
  const streamContext = useMemo(
    () => buildDashboardRuntimeStreamMessageContext(params),
    [
      params.incrementReportRefetchKey,
      params.normalizedWorkdir,
      params.queryClient,
      params.setAgentActivityHistoryMap,
      params.setAgentActivityMap,
      params.setAgentProgressMap,
      params.setDirectiveMessage,
      params.setSelectedChiefGroupId,
    ],
  );

  useEffect(() => {
    if (!params.normalizedWorkdir) {
      return;
    }

    const socket = new WebSocket(getRuntimeWebSocketUrl());

    socket.onopen = () => {
      socket.send(buildRuntimeSubscriptionMessage(params.normalizedWorkdir));
    };

    socket.onmessage = (event) => {
      handleDashboardRuntimeSocketMessage({
        rawData: String(event.data),
        streamContext,
      });
    };

    return () => {
      socket.close();
    };
  }, [params.normalizedWorkdir, streamContext]);
}
