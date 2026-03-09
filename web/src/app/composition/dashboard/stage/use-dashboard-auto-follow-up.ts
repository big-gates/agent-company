import { useMemo, useRef, useState } from "react";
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
import {
  buildAutoFollowUpHintText,
} from "@/app/composition/dashboard/stage/dashboard-stage-presentation";
import type { DashboardRuntimeStageContext } from "@/app/composition/dashboard/runtime/dashboard-runtime-stage-context";
import { useDashboardAutoFollowUpLifecycle } from "@/app/composition/dashboard/stage/use-dashboard-auto-follow-up-lifecycle";
import { getCycleReport } from "@/features/runtime-control/api/runtime-api";
import type {
  CycleReport,
  RuntimeSnapshot,
} from "@/features/runtime-control/model/runtime-types";

type UseDashboardAutoFollowUpParams = {
  normalizedWorkdir: string;
  hasChiefTarget: boolean;
  runtimeSnapshot: RuntimeSnapshot | undefined;
  runtimeStageContext: Pick<
    DashboardRuntimeStageContext,
    "activeWorkId" | "currentStage" | "isCycleCompleted"
  >;
  isSubmitDirectivePending: boolean;
  submitDirective: (instruction: string) => Promise<{ directiveId: string }>;
  setDirectiveMessage: (message: string) => void;
};

export function useDashboardAutoFollowUp({
  normalizedWorkdir,
  hasChiefTarget,
  runtimeSnapshot,
  runtimeStageContext,
  isSubmitDirectivePending,
  submitDirective,
  setDirectiveMessage,
}: UseDashboardAutoFollowUpParams) {
  const [autoFollowUpEnabled, setAutoFollowUpEnabled] = useState(false);
  const autoFollowUpSubmittedKeysRef = useRef<Set<string>>(new Set());
  const autoFollowUpSubmittingRef = useRef(false);
  const autoFollowUpRetryAfterMsRef = useRef(0);
  const autoFollowUpStopAfterCurrentRef = useRef(false);
  const runtimeRefs = useMemo(
    () => ({
      autoFollowUpRetryAfterMsRef,
      autoFollowUpStopAfterCurrentRef,
      autoFollowUpSubmittedKeysRef,
      autoFollowUpSubmittingRef,
    }),
    [],
  );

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
      autoFollowUpStopAfterCurrent: autoFollowUpStopAfterCurrentRef.current,
      compoundFollowUpSuggestion,
      currentStage: runtimeStageContext.currentStage,
      followUpTargetWorkId,
      hasChiefTarget,
      isCycleCompleted: runtimeStageContext.isCycleCompleted,
      isFetching: compoundFollowUpQuery.isFetching,
    });
  }, [
    autoFollowUpEnabled,
    compoundFollowUpQuery.isFetching,
    compoundFollowUpSuggestion,
    followUpTargetWorkId,
    hasChiefTarget,
    runtimeStageContext.currentStage,
    runtimeStageContext.isCycleCompleted,
  ]);

  const autoFollowUpHintText = buildAutoFollowUpHintText(
    autoFollowUpEnabled,
    autoFollowUpStopAfterCurrentRef.current,
  );

  const { onToggleAutoFollowUp } = useDashboardAutoFollowUpLifecycle({
    autoFollowUpEnabled,
    runtimeRefs,
    compoundFollowUpQueryIsFetching: compoundFollowUpQuery.isFetching,
    compoundFollowUpSuggestion,
    followUpTargetWorkId,
    hasChiefTarget,
    isSubmitDirectivePending,
    normalizedWorkdir,
    setAutoFollowUpEnabled,
    setDirectiveMessage,
    submitDirective,
  });

  return {
    autoFollowUpEnabled,
    autoFollowUpHintText,
    autoFollowUpStopAfterCurrent: autoFollowUpStopAfterCurrentRef.current,
    canApplyFollowUpDraft,
    canEnableAutoFollowUp,
    compoundFollowUpStatusText,
    compoundFollowUpSuggestion,
    onToggleAutoFollowUp,
  };
}
