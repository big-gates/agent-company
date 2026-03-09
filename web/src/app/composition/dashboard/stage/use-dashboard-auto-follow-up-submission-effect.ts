import { useEffect } from "react";

import type { DashboardAutoFollowUpLifecycleControlParams } from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-lifecycle-model";
import {
  submitAutoFollowUpDirective,
} from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-submission-helpers";
import {
  finalizeAutoFollowUpStopAfterCurrent,
  handleMissingAutoFollowUpWorkdir,
  resolveAutoFollowUpSubmissionAttemptForEffect,
} from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-submission-effect-helpers";

export function useDashboardAutoFollowUpSubmissionEffect({
  autoFollowUpEnabled,
  compoundFollowUpQueryIsFetching,
  compoundFollowUpSuggestion,
  followUpTargetWorkId,
  hasChiefTarget,
  isSubmitDirectivePending,
  normalizedWorkdir,
  runtimeRefs,
  setAutoFollowUpEnabledForCurrentWorkdir,
  setDirectiveMessage,
  submitDirective,
}: DashboardAutoFollowUpLifecycleControlParams) {
  useEffect(() => {
    if (!autoFollowUpEnabled) {
      return;
    }
    if (
      handleMissingAutoFollowUpWorkdir({
        normalizedWorkdir,
        setAutoFollowUpEnabledForCurrentWorkdir,
      })
    ) {
      return;
    }
    if (
      finalizeAutoFollowUpStopAfterCurrent({
        runtimeRefs,
        isSubmitDirectivePending,
        setAutoFollowUpEnabledForCurrentWorkdir,
        setDirectiveMessage,
      })
    ) {
      return;
    }
    const submissionAttempt = resolveAutoFollowUpSubmissionAttemptForEffect({
      compoundFollowUpQueryIsFetching,
      compoundFollowUpSuggestion,
      followUpTargetWorkId,
      hasChiefTarget,
      isSubmitDirectivePending,
      runtimeRefs,
    });
    if (!submissionAttempt) {
      return;
    }

    void submitAutoFollowUpDirective({
      attempt: submissionAttempt,
      autoFollowUpRetryAfterMsRef: runtimeRefs.autoFollowUpRetryAfterMsRef,
      autoFollowUpStopAfterCurrentRef: runtimeRefs.autoFollowUpStopAfterCurrentRef,
      autoFollowUpSubmittedKeysRef: runtimeRefs.autoFollowUpSubmittedKeysRef,
      autoFollowUpSubmittingRef: runtimeRefs.autoFollowUpSubmittingRef,
      followUpTargetWorkId,
      setAutoFollowUpEnabledForCurrentWorkdir,
      setDirectiveMessage,
      submitDirective,
    });
  }, [
    autoFollowUpEnabled,
    compoundFollowUpQueryIsFetching,
    compoundFollowUpSuggestion,
    followUpTargetWorkId,
    hasChiefTarget,
    isSubmitDirectivePending,
    normalizedWorkdir,
    runtimeRefs,
    setAutoFollowUpEnabledForCurrentWorkdir,
    setDirectiveMessage,
    submitDirective,
  ]);
}
