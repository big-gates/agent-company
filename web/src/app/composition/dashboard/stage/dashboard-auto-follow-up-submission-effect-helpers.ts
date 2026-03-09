import {
  shouldFinalizeStopAfterCurrent,
  stopAutoFollowUp,
  type AutoFollowUpRuntimeRefs,
} from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-lifecycle-helpers";
import {
  resolveAutoFollowUpSubmissionAttempt,
} from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-submission-helpers";
import type { DashboardCompoundFollowUpSuggestion } from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-model";

export function handleMissingAutoFollowUpWorkdir({
  normalizedWorkdir,
  setAutoFollowUpEnabledForCurrentWorkdir,
}: {
  normalizedWorkdir: string;
  setAutoFollowUpEnabledForCurrentWorkdir: (enabled: boolean) => void;
}) {
  if (normalizedWorkdir) {
    return false;
  }

  setAutoFollowUpEnabledForCurrentWorkdir(false);
  return true;
}

export function finalizeAutoFollowUpStopAfterCurrent({
  runtimeRefs,
  isSubmitDirectivePending,
  setAutoFollowUpEnabledForCurrentWorkdir,
  setDirectiveMessage,
}: {
  runtimeRefs: AutoFollowUpRuntimeRefs;
  isSubmitDirectivePending: boolean;
  setAutoFollowUpEnabledForCurrentWorkdir: (enabled: boolean) => void;
  setDirectiveMessage: (message: string) => void;
}) {
  if (!runtimeRefs.autoFollowUpStopAfterCurrentRef.current) {
    return false;
  }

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

  return true;
}

export function resolveAutoFollowUpSubmissionAttemptForEffect({
  compoundFollowUpQueryIsFetching,
  compoundFollowUpSuggestion,
  followUpTargetWorkId,
  hasChiefTarget,
  isSubmitDirectivePending,
  runtimeRefs,
}: {
  compoundFollowUpQueryIsFetching: boolean;
  compoundFollowUpSuggestion: DashboardCompoundFollowUpSuggestion | null;
  followUpTargetWorkId: string;
  hasChiefTarget: boolean;
  isSubmitDirectivePending: boolean;
  runtimeRefs: AutoFollowUpRuntimeRefs;
}) {
  if (!hasChiefTarget) {
    return null;
  }

  return resolveAutoFollowUpSubmissionAttempt(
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
}
