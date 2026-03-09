import {
  resolveDashboardAutoFollowUpDerivations,
} from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-derivation-helpers";
import { useDashboardCompoundFollowUpQuery } from "@/app/composition/dashboard/stage/use-dashboard-compound-follow-up-query";
import type { DashboardRuntimeStageContext } from "@/app/composition/dashboard/runtime/dashboard-runtime-stage-context";
import type { RuntimeSnapshot } from "@/features/runtime-control/model/runtime-types";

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
  const {
    compoundFollowUpQueryIsFetching,
    compoundFollowUpSuggestion,
    followUpTargetWorkId,
  } = useDashboardCompoundFollowUpQuery({
    autoFollowUpEnabled,
    normalizedWorkdir,
    runtimeSnapshot,
    runtimeStageContext,
  });
  const {
    canApplyFollowUpDraft,
    canEnableAutoFollowUp,
    compoundFollowUpStatusText,
  } = resolveDashboardAutoFollowUpDerivations({
    autoFollowUpEnabled,
    autoFollowUpStopAfterCurrent,
    compoundFollowUpQueryIsFetching,
    compoundFollowUpSuggestion,
    followUpTargetWorkId,
    hasChiefTarget,
    isSubmitDirectivePending,
    normalizedWorkdir,
    runtimeStageContext,
  });

  return {
    canApplyFollowUpDraft,
    canEnableAutoFollowUp,
    compoundFollowUpQueryIsFetching,
    compoundFollowUpStatusText,
    compoundFollowUpSuggestion,
    followUpTargetWorkId,
  };
}
