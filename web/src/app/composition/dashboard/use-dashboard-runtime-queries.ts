import { useState } from "react";
import { useQuery } from "@tanstack/react-query";

import {
  getRuntimeOrgChart,
  getRuntimeSettings,
  getRuntimeStatus,
  getRuntimeScalingPolicy,
  getRuntimeWorktrees,
} from "@/features/runtime-control/api/runtime-api";
import type { RuntimeWorktreeItem } from "@/features/runtime-control/model/runtime-types";
import { queryKeys } from "@/shared/api/query-keys";

type UseDashboardRuntimeQueriesParams = {
  normalizedWorkdir: string;
};

export function useDashboardRuntimeQueries({
  normalizedWorkdir,
}: UseDashboardRuntimeQueriesParams) {
  const [selectedChiefGroupId, setSelectedChiefGroupId] = useState("");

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

  const selectedGroupId =
    selectedChiefGroupId ||
    orgChartQuery.data?.groups.find((group) => !!group.chiefAgentId)?.groupId ||
    orgChartQuery.data?.groups[0]?.groupId ||
    "";

  return {
    hasChiefTarget:
      (orgChartQuery.data?.groups ?? []).some((group) => !!group.chiefAgentId) || false,
    orgChartQuery,
    runtimeSettingsQuery,
    runtimeStatusQuery,
    runtimeWorktreeItems: runtimeWorktreesQuery.data?.items ?? ([] as RuntimeWorktreeItem[]),
    runtimeWorktreesQuery,
    scalingPolicyQuery,
    selectedChiefGroupId,
    selectedGroupId,
    setSelectedChiefGroupId,
  };
}
