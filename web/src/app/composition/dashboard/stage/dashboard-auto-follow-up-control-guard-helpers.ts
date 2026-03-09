import type {
  DashboardCompoundFollowUpSuggestion,
} from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-model";
import type { AutoFollowUpRuntimeRefs } from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-runtime-ref-helpers";

interface ShouldSkipAutoFollowUpSubmissionParams {
  compoundFollowUpQueryIsFetching: boolean;
  compoundFollowUpSuggestion: DashboardCompoundFollowUpSuggestion | null;
  followUpTargetWorkId: string;
  hasChiefTarget: boolean;
  isSubmitDirectivePending: boolean;
  nowMs: number;
}

export function shouldSkipAutoFollowUpSubmission(
  {
    compoundFollowUpQueryIsFetching,
    compoundFollowUpSuggestion,
    followUpTargetWorkId,
    hasChiefTarget,
    isSubmitDirectivePending,
    nowMs,
  }: ShouldSkipAutoFollowUpSubmissionParams,
  {
    autoFollowUpRetryAfterMsRef,
    autoFollowUpSubmittingRef,
  }: Pick<
    AutoFollowUpRuntimeRefs,
    "autoFollowUpRetryAfterMsRef" | "autoFollowUpSubmittingRef"
  >,
) {
  if (!hasChiefTarget) {
    return true;
  }

  if (compoundFollowUpQueryIsFetching || !followUpTargetWorkId) {
    return true;
  }

  if (!compoundFollowUpSuggestion) {
    return true;
  }

  if (isSubmitDirectivePending || autoFollowUpSubmittingRef.current) {
    return true;
  }

  if (nowMs < autoFollowUpRetryAfterMsRef.current) {
    return true;
  }

  return false;
}

export function shouldFinalizeStopAfterCurrent({
  autoFollowUpStopAfterCurrentRef,
  autoFollowUpSubmittingRef,
  isSubmitDirectivePending,
}: {
  autoFollowUpStopAfterCurrentRef: AutoFollowUpRuntimeRefs["autoFollowUpStopAfterCurrentRef"];
  autoFollowUpSubmittingRef: AutoFollowUpRuntimeRefs["autoFollowUpSubmittingRef"];
  isSubmitDirectivePending: boolean;
}) {
  return (
    autoFollowUpStopAfterCurrentRef.current &&
    !isSubmitDirectivePending &&
    !autoFollowUpSubmittingRef.current
  );
}
