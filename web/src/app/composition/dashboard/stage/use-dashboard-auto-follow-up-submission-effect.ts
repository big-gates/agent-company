import { useEffect } from "react";

import type { DashboardAutoFollowUpLifecycleControlParams } from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-lifecycle-model";
import {
  shouldFinalizeStopAfterCurrent,
  stopAutoFollowUp,
} from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-lifecycle-helpers";
import {
  resolveAutoFollowUpSubmissionAttempt,
  submitAutoFollowUpDirective,
} from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-submission-helpers";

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
    if (!normalizedWorkdir) {
      setAutoFollowUpEnabledForCurrentWorkdir(false);
      return;
    }
    if (runtimeRefs.autoFollowUpStopAfterCurrentRef.current) {
      if (
        shouldFinalizeStopAfterCurrent({
          autoFollowUpStopAfterCurrentRef: runtimeRefs.autoFollowUpStopAfterCurrentRef,
          autoFollowUpSubmittingRef: runtimeRefs.autoFollowUpSubmittingRef,
          isSubmitDirectivePending,
        })
      ) {
        stopAutoFollowUp({
          autoFollowUpRetryAfterMsRef: runtimeRefs.autoFollowUpRetryAfterMsRef,
          autoFollowUpStopAfterCurrentRef: runtimeRefs.autoFollowUpStopAfterCurrentRef,
          message: "현재 진행 중인 후속 실행 완료 후 자동 연쇄 실행을 중지했습니다.",
          setAutoFollowUpEnabledForCurrentWorkdir,
          setDirectiveMessage,
        });
      }
      return;
    }
    if (!hasChiefTarget) {
      return;
    }

    const submissionAttempt = resolveAutoFollowUpSubmissionAttempt(
      {
        compoundFollowUpQueryIsFetching,
        compoundFollowUpSuggestion,
        followUpTargetWorkId,
        hasChiefTarget,
        isSubmitDirectivePending,
        nowMs: Date.now(),
      },
      {
        autoFollowUpRetryAfterMsRef: runtimeRefs.autoFollowUpRetryAfterMsRef,
        autoFollowUpSubmittedKeysRef: runtimeRefs.autoFollowUpSubmittedKeysRef,
        autoFollowUpSubmittingRef: runtimeRefs.autoFollowUpSubmittingRef,
      },
    );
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
