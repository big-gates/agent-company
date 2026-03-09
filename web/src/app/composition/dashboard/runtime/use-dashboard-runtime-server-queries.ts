import { useQuery } from "@tanstack/react-query";

import {
  getRuntimeOrgChart,
  getRuntimeScalingPolicy,
  getRuntimeSettings,
  getRuntimeStatus,
  getRuntimeWorktrees,
} from "@/features/runtime-control/api/runtime-api";
import { queryKeys } from "@/shared/api/query-keys";

type UseDashboardRuntimeServerQueriesParams = {
  normalizedWorkdir: string;
};

export function useDashboardRuntimeServerQueries({
  normalizedWorkdir,
}: UseDashboardRuntimeServerQueriesParams) {
  const orgChartQuery = useQuery({
    queryKey: queryKeys.runtime.orgChart(normalizedWorkdir || "none"),
    queryFn: () => getRuntimeOrgChart(normalizedWorkdir),
    enabled: !!normalizedWorkdir,
    staleTime: 10_000,
  });

  const runtimeStatusQuery = useQuery({
    queryKey: queryKeys.runtime.status(normalizedWorkdir || "none"),
    queryFn: () => getRuntimeStatus(normalizedWorkdir),
    enabled: !!normalizedWorkdir,
    staleTime: 2_000,
    refetchInterval: false,
  });

  const scalingPolicyQuery = useQuery({
    queryKey: queryKeys.runtime.scalingPolicy(normalizedWorkdir || "none"),
    queryFn: () => getRuntimeScalingPolicy(normalizedWorkdir),
    enabled: !!normalizedWorkdir,
    staleTime: 10_000,
  });

  const runtimeSettingsQuery = useQuery({
    queryKey: ["runtime", "settings"],
    queryFn: getRuntimeSettings,
    staleTime: 10_000,
    refetchOnWindowFocus: false,
  });

  const runtimeWorktreesQuery = useQuery({
    queryKey: ["runtime", "worktrees", normalizedWorkdir || "none"],
    queryFn: () => getRuntimeWorktrees(normalizedWorkdir),
    enabled: !!normalizedWorkdir,
    staleTime: 5_000,
  });

  return {
    orgChartQuery,
    runtimeSettingsQuery,
    runtimeStatusQuery,
    runtimeWorktreesQuery,
    scalingPolicyQuery,
  };
}
