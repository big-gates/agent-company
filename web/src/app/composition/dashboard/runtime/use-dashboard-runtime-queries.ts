import { useState } from "react";

import {
  hasRuntimeChiefTarget,
  resolveSelectedRuntimeGroupId,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-query-selection-helpers";
import { useDashboardRuntimeServerQueries } from "@/app/composition/dashboard/runtime/use-dashboard-runtime-server-queries";
import type { RuntimeWorktreeItem } from "@/features/runtime-control/model/runtime-types";

type UseDashboardRuntimeQueriesParams = {
  normalizedWorkdir: string;
};

export function useDashboardRuntimeQueries({
  normalizedWorkdir,
}: UseDashboardRuntimeQueriesParams) {
  const [selectedChiefGroupId, setSelectedChiefGroupId] = useState("");
  const runtimeServerQueries = useDashboardRuntimeServerQueries({
    normalizedWorkdir,
  });
  const orgChartGroups = runtimeServerQueries.orgChartQuery.data?.groups ?? [];
  const selectedGroupId = resolveSelectedRuntimeGroupId(
    selectedChiefGroupId,
    orgChartGroups,
  );

  return {
    hasChiefTarget: hasRuntimeChiefTarget(orgChartGroups),
    ...runtimeServerQueries,
    runtimeWorktreeItems:
      runtimeServerQueries.runtimeWorktreesQuery.data?.items ?? ([] as RuntimeWorktreeItem[]),
    selectedChiefGroupId,
    selectedGroupId,
    setSelectedChiefGroupId,
  };
}
