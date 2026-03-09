import type {
  DashboardCompoundFollowUpSuggestion,
} from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-helpers";

type AutoFollowUpRuntimeRefs = {
  autoFollowUpRetryAfterMsRef: { current: number };
  autoFollowUpStopAfterCurrentRef: { current: boolean };
  autoFollowUpSubmittedKeysRef: { current: Set<string> };
  autoFollowUpSubmittingRef: { current: boolean };
};

interface ShouldSkipAutoFollowUpSubmissionParams {
  compoundFollowUpQueryIsFetching: boolean;
  compoundFollowUpSuggestion: DashboardCompoundFollowUpSuggestion | null;
  followUpTargetWorkId: string;
  hasChiefTarget: boolean;
  isSubmitDirectivePending: boolean;
  nowMs: number;
}

export function resetAutoFollowUpRuntimeState({
  autoFollowUpRetryAfterMsRef,
  autoFollowUpStopAfterCurrentRef,
  autoFollowUpSubmittedKeysRef,
  autoFollowUpSubmittingRef,
}: AutoFollowUpRuntimeRefs) {
  autoFollowUpSubmittedKeysRef.current.clear();
  autoFollowUpSubmittingRef.current = false;
  autoFollowUpRetryAfterMsRef.current = 0;
  autoFollowUpStopAfterCurrentRef.current = false;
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

export function buildAutoFollowUpSubmissionKey(
  followUpTargetWorkId: string,
  directiveDraft: string,
) {
  return [followUpTargetWorkId, directiveDraft].join("::");
}
