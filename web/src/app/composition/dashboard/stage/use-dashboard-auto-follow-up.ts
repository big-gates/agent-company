import { useMemo, useRef, useState } from "react";
import { useQuery } from "@tanstack/react-query";

import {
  buildCompoundFollowUpSuggestion,
  findLatestCompletedWorkForFollowUp,
  resolveCompoundFollowUpStatusText,
  type DashboardCompoundFollowUpSuggestion,
} from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-helpers";
import {
  buildAutoFollowUpHintText,
} from "@/app/composition/dashboard/stage/dashboard-stage-presentation";
import type { DashboardRuntimeStageContext } from "@/app/composition/dashboard/runtime/dashboard-runtime-stage-context";
import { useDashboardAutoFollowUpLifecycle } from "@/app/composition/dashboard/stage/use-dashboard-auto-follow-up-lifecycle";
import { getCycleReport } from "@/features/runtime-control/api/runtime-api";
import type { RuntimeSnapshot } from "@/features/runtime-control/model/runtime-types";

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

  const latestCompletedWorkForFollowUp = useMemo(() => {
    return findLatestCompletedWorkForFollowUp(runtimeSnapshot);
  }, [runtimeSnapshot?.events, runtimeSnapshot?.tasks]);

  const followUpTargetWorkId =
    runtimeStageContext.activeWorkId ||
    (autoFollowUpEnabled ? latestCompletedWorkForFollowUp?.workId ?? "" : "");

  const compoundFollowUpQuery = useQuery({
    queryKey: [
      "runtime",
      "cycle-report-follow-up",
      normalizedWorkdir || "none",
      followUpTargetWorkId || "none",
    ],
    queryFn: () => getCycleReport(normalizedWorkdir, followUpTargetWorkId),
    enabled:
      !!normalizedWorkdir &&
      !!followUpTargetWorkId &&
      (autoFollowUpEnabled ||
        (runtimeStageContext.currentStage === "COMPOUND" &&
          !runtimeStageContext.isCycleCompleted)),
    staleTime: 5_000,
    refetchInterval:
      autoFollowUpEnabled ||
      (runtimeStageContext.currentStage === "COMPOUND" &&
        !runtimeStageContext.isCycleCompleted)
        ? 10_000
        : false,
  });

  const compoundFollowUpSuggestion = useMemo<DashboardCompoundFollowUpSuggestion | null>(() => {
    return buildCompoundFollowUpSuggestion(compoundFollowUpQuery.data);
  }, [compoundFollowUpQuery.data]);

  const canSubmitDirective =
    !!normalizedWorkdir && hasChiefTarget && !isSubmitDirectivePending;
  const canApplyFollowUpDraft =
    !!compoundFollowUpSuggestion?.directiveDraft && canSubmitDirective;
  const canEnableAutoFollowUp =
    !!normalizedWorkdir &&
    hasChiefTarget &&
    !isSubmitDirectivePending;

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
    autoFollowUpRetryAfterMsRef,
    autoFollowUpStopAfterCurrentRef,
    autoFollowUpSubmittedKeysRef,
    autoFollowUpSubmittingRef,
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
