import { useMemo } from "react";
import { useQuery } from "@tanstack/react-query";

import {
  buildCompoundFollowUpSuggestion,
  findLatestCompletedWorkForFollowUp,
} from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-helpers";
import {
  buildCompoundFollowUpQueryKey,
  resolveCompoundFollowUpQueryState,
  resolveFollowUpTargetWorkId,
} from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-query-helpers";
import type { DashboardRuntimeStageContext } from "@/app/composition/dashboard/runtime/dashboard-runtime-stage-context";
import { getCycleReport } from "@/features/runtime-control/api/runtime-api";
import type {
  CycleReport,
  RuntimeSnapshot,
} from "@/features/runtime-control/model/runtime-types";

interface UseDashboardCompoundFollowUpQueryParams {
  autoFollowUpEnabled: boolean;
  normalizedWorkdir: string;
  runtimeSnapshot: RuntimeSnapshot | undefined;
  runtimeStageContext: Pick<
    DashboardRuntimeStageContext,
    "activeWorkId" | "currentStage" | "isCycleCompleted"
  >;
}

export function useDashboardCompoundFollowUpQuery({
  autoFollowUpEnabled,
  normalizedWorkdir,
  runtimeSnapshot,
  runtimeStageContext,
}: UseDashboardCompoundFollowUpQueryParams) {
  const latestCompletedWorkForFollowUp = useMemo(() => {
    return findLatestCompletedWorkForFollowUp(runtimeSnapshot);
  }, [runtimeSnapshot?.events, runtimeSnapshot?.tasks]);

  const followUpTargetWorkId = resolveFollowUpTargetWorkId({
    activeWorkId: runtimeStageContext.activeWorkId,
    autoFollowUpEnabled,
    latestCompletedWorkId: latestCompletedWorkForFollowUp?.workId ?? "",
  });
  const compoundFollowUpQueryState = resolveCompoundFollowUpQueryState({
    autoFollowUpEnabled,
    currentStage: runtimeStageContext.currentStage,
    isCycleCompleted: runtimeStageContext.isCycleCompleted,
    normalizedWorkdir,
    followUpTargetWorkId,
  });

  const compoundFollowUpQuery = useQuery<CycleReport>({
    queryKey: buildCompoundFollowUpQueryKey(normalizedWorkdir, followUpTargetWorkId),
    queryFn: () => getCycleReport(normalizedWorkdir, followUpTargetWorkId),
    enabled: compoundFollowUpQueryState.enabled,
    staleTime: 5_000,
    refetchInterval: compoundFollowUpQueryState.refetchInterval,
  });

  const compoundFollowUpSuggestion = useMemo(() => {
    return buildCompoundFollowUpSuggestion(compoundFollowUpQuery.data);
  }, [compoundFollowUpQuery.data]);

  return {
    compoundFollowUpQueryIsFetching: compoundFollowUpQuery.isFetching,
    compoundFollowUpSuggestion,
    followUpTargetWorkId,
  };
}
