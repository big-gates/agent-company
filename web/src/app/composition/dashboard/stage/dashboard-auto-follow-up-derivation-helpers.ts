import {
  resolveAutoFollowUpControlState,
} from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-query-helpers";
import {
  resolveCompoundFollowUpStatusText,
} from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-status-helpers";
import type { DashboardCompoundFollowUpSuggestion } from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-model";
import type { DashboardRuntimeStageContext } from "@/app/composition/dashboard/runtime/dashboard-runtime-stage-context";

interface ResolveDashboardAutoFollowUpDerivationsParams {
  autoFollowUpEnabled: boolean;
  autoFollowUpStopAfterCurrent: boolean;
  compoundFollowUpQueryIsFetching: boolean;
  compoundFollowUpSuggestion: DashboardCompoundFollowUpSuggestion | null;
  followUpTargetWorkId: string;
  hasChiefTarget: boolean;
  isSubmitDirectivePending: boolean;
  normalizedWorkdir: string;
  runtimeStageContext: Pick<DashboardRuntimeStageContext, "currentStage" | "isCycleCompleted">;
}

export function resolveDashboardAutoFollowUpDerivations({
  autoFollowUpEnabled,
  autoFollowUpStopAfterCurrent,
  compoundFollowUpQueryIsFetching,
  compoundFollowUpSuggestion,
  followUpTargetWorkId,
  hasChiefTarget,
  isSubmitDirectivePending,
  normalizedWorkdir,
  runtimeStageContext,
}: ResolveDashboardAutoFollowUpDerivationsParams) {
  const controlState = resolveAutoFollowUpControlState({
    compoundFollowUpSuggestion,
    hasChiefTarget,
    isSubmitDirectivePending,
    normalizedWorkdir,
  });

  return {
    ...controlState,
    compoundFollowUpStatusText: resolveCompoundFollowUpStatusText({
      autoFollowUpEnabled,
      autoFollowUpStopAfterCurrent,
      compoundFollowUpSuggestion,
      currentStage: runtimeStageContext.currentStage,
      followUpTargetWorkId,
      hasChiefTarget,
      isCycleCompleted: runtimeStageContext.isCycleCompleted,
      isFetching: compoundFollowUpQueryIsFetching,
    }),
  };
}
