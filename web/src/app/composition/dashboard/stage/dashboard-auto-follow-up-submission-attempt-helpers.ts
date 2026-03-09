import {
  shouldSkipAutoFollowUpSubmission,
  type AutoFollowUpRuntimeRefs,
} from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-lifecycle-helpers";
import type {
  AutoFollowUpSubmissionAttempt,
  ResolveAutoFollowUpSubmissionAttemptParams,
} from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-submission-model";

function buildAutoFollowUpSubmissionKey(
  followUpTargetWorkId: string,
  directiveDraft: string,
) {
  return [followUpTargetWorkId, directiveDraft].join("::");
}

export function resolveAutoFollowUpSubmissionAttempt(
  {
    compoundFollowUpQueryIsFetching,
    compoundFollowUpSuggestion,
    followUpTargetWorkId,
    hasChiefTarget,
    isSubmitDirectivePending,
    nowMs,
  }: ResolveAutoFollowUpSubmissionAttemptParams,
  {
    autoFollowUpRetryAfterMsRef,
    autoFollowUpSubmittedKeysRef,
    autoFollowUpSubmittingRef,
  }: Pick<
    AutoFollowUpRuntimeRefs,
    | "autoFollowUpRetryAfterMsRef"
    | "autoFollowUpSubmittedKeysRef"
    | "autoFollowUpSubmittingRef"
  >,
): AutoFollowUpSubmissionAttempt | null {
  if (
    shouldSkipAutoFollowUpSubmission(
      {
        compoundFollowUpQueryIsFetching,
        compoundFollowUpSuggestion,
        followUpTargetWorkId,
        hasChiefTarget,
        isSubmitDirectivePending,
        nowMs,
      },
      {
        autoFollowUpRetryAfterMsRef,
        autoFollowUpSubmittingRef,
      },
    )
  ) {
    return null;
  }

  if (!compoundFollowUpSuggestion) {
    return null;
  }

  const submissionKey = buildAutoFollowUpSubmissionKey(
    followUpTargetWorkId,
    compoundFollowUpSuggestion.directiveDraft,
  );
  if (autoFollowUpSubmittedKeysRef.current.has(submissionKey)) {
    return null;
  }

  return {
    followUpSuggestion: compoundFollowUpSuggestion,
    submissionKey,
  };
}
