import type {
  DashboardAutoFollowUpControlState,
  DashboardCompoundFollowUpQueryState,
  DashboardCompoundFollowUpSuggestion,
} from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-model";

interface ResolveFollowUpTargetWorkIdParams {
  activeWorkId: string;
  autoFollowUpEnabled: boolean;
  latestCompletedWorkId: string;
}

interface ResolveCompoundFollowUpQueryStateParams {
  autoFollowUpEnabled: boolean;
  currentStage: string | null;
  isCycleCompleted: boolean;
  normalizedWorkdir: string;
  followUpTargetWorkId: string;
}

interface ResolveAutoFollowUpControlStateParams {
  compoundFollowUpSuggestion: DashboardCompoundFollowUpSuggestion | null;
  hasChiefTarget: boolean;
  isSubmitDirectivePending: boolean;
  normalizedWorkdir: string;
}

export function resolveFollowUpTargetWorkId({
  activeWorkId,
  autoFollowUpEnabled,
  latestCompletedWorkId,
}: ResolveFollowUpTargetWorkIdParams) {
  return activeWorkId || (autoFollowUpEnabled ? latestCompletedWorkId : "");
}

export function resolveCompoundFollowUpQueryState({
  autoFollowUpEnabled,
  currentStage,
  isCycleCompleted,
  normalizedWorkdir,
  followUpTargetWorkId,
}: ResolveCompoundFollowUpQueryStateParams): DashboardCompoundFollowUpQueryState {
  const shouldTrackCompoundStage =
    currentStage === "COMPOUND" && !isCycleCompleted;
  const enabled =
    !!normalizedWorkdir &&
    !!followUpTargetWorkId &&
    (autoFollowUpEnabled || shouldTrackCompoundStage);

  return {
    enabled,
    refetchInterval: autoFollowUpEnabled || shouldTrackCompoundStage ? 10_000 : false,
  };
}

export function buildCompoundFollowUpQueryKey(
  normalizedWorkdir: string,
  followUpTargetWorkId: string,
) {
  return [
    "runtime",
    "cycle-report-follow-up",
    normalizedWorkdir || "none",
    followUpTargetWorkId || "none",
  ];
}

export function resolveAutoFollowUpControlState({
  compoundFollowUpSuggestion,
  hasChiefTarget,
  isSubmitDirectivePending,
  normalizedWorkdir,
}: ResolveAutoFollowUpControlStateParams): DashboardAutoFollowUpControlState {
  const canSubmitDirective =
    !!normalizedWorkdir && hasChiefTarget && !isSubmitDirectivePending;

  return {
    canApplyFollowUpDraft:
      !!compoundFollowUpSuggestion?.directiveDraft && canSubmitDirective,
    canEnableAutoFollowUp: canSubmitDirective,
  };
}
