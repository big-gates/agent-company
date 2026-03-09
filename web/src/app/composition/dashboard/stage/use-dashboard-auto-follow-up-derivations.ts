import { useMemo } from "react";
import { useQuery } from "@tanstack/react-query";

import {
  buildCompoundFollowUpSuggestion,
  findLatestCompletedWorkForFollowUp,
} from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-helpers";
import type { DashboardCompoundFollowUpSuggestion } from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-model";
import {
  buildCompoundFollowUpQueryKey,
  resolveAutoFollowUpControlState,
  resolveCompoundFollowUpQueryState,
  resolveFollowUpTargetWorkId,
} from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-query-helpers";
import {
  resolveCompoundFollowUpStatusText,
} from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-status-helpers";
import type { DashboardRuntimeStageContext } from "@/app/composition/dashboard/runtime/dashboard-runtime-stage-context";
import { getCycleReport } from "@/features/runtime-control/api/runtime-api";
import type {
  CycleReport,
  RuntimeSnapshot,
} from "@/features/runtime-control/model/runtime-types";

interface UseDashboardAutoFollowUpDerivationsParams {
  autoFollowUpEnabled: boolean;
  autoFollowUpStopAfterCurrent: boolean;
  hasChiefTarget: boolean;
  isSubmitDirectivePending: boolean;
  normalizedWorkdir: string;
  runtimeSnapshot: RuntimeSnapshot | undefined;
  runtimeStageContext: Pick<
    DashboardRuntimeStageContext,
    "activeWorkId" | "currentStage" | "isCycleCompleted"
  >;
}

export function useDashboardAutoFollowUpDerivations({
  autoFollowUpEnabled,
  autoFollowUpStopAfterCurrent,
  hasChiefTarget,
  isSubmitDirectivePending,
  normalizedWorkdir,
  runtimeSnapshot,
  runtimeStageContext,
}: UseDashboardAutoFollowUpDerivationsParams) {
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

  const compoundFollowUpSuggestion = useMemo<DashboardCompoundFollowUpSuggestion | null>(() => {
    return buildCompoundFollowUpSuggestion(compoundFollowUpQuery.data);
  }, [compoundFollowUpQuery.data]);

  const { canApplyFollowUpDraft, canEnableAutoFollowUp } =
    resolveAutoFollowUpControlState({
      compoundFollowUpSuggestion,
      hasChiefTarget,
      isSubmitDirectivePending,
      normalizedWorkdir,
    });

  const compoundFollowUpStatusText = useMemo(() => {
    return resolveCompoundFollowUpStatusText({
      autoFollowUpEnabled,
      autoFollowUpStopAfterCurrent,
      compoundFollowUpSuggestion,
      currentStage: runtimeStageContext.currentStage,
      followUpTargetWorkId,
      hasChiefTarget,
      isCycleCompleted: runtimeStageContext.isCycleCompleted,
      isFetching: compoundFollowUpQuery.isFetching,
    });
  }, [
    autoFollowUpEnabled,
    autoFollowUpStopAfterCurrent,
    compoundFollowUpQuery.isFetching,
    compoundFollowUpSuggestion,
    followUpTargetWorkId,
    hasChiefTarget,
    runtimeStageContext.currentStage,
    runtimeStageContext.isCycleCompleted,
  ]);

  return {
    canApplyFollowUpDraft,
    canEnableAutoFollowUp,
    compoundFollowUpQueryIsFetching: compoundFollowUpQuery.isFetching,
    compoundFollowUpStatusText,
    compoundFollowUpSuggestion,
    followUpTargetWorkId,
  };
}
