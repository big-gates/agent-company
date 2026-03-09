import { useMutation, type QueryClient } from "@tanstack/react-query";

import { updateAgent } from "@/features/agent-management/api/agents-api";
import { queryKeys } from "@/shared/api/query-keys";

interface UseDashboardCanvasAgentMutationParams {
  normalizedWorkdir: string;
  queryClient: QueryClient;
}

export function useDashboardCanvasAgentMutation({
  normalizedWorkdir,
  queryClient,
}: UseDashboardCanvasAgentMutationParams) {
  return useMutation({
    mutationFn: (args: { agentId: string; reportsTo: string | null }) =>
      updateAgent(normalizedWorkdir, args.agentId, { reportsTo: args.reportsTo }),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: queryKeys.agents.list(normalizedWorkdir) });
      void queryClient.invalidateQueries({
        queryKey: queryKeys.runtime.orgChart(normalizedWorkdir),
      });
      void queryClient.invalidateQueries({
        queryKey: ["runtime", "scaling-status", normalizedWorkdir],
      });
    },
  });
}
