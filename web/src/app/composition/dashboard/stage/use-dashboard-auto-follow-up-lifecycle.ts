import { type MutableRefObject, useCallback, useEffect } from "react";

import type { DashboardCompoundFollowUpSuggestion } from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-helpers";
import {
  enableAutoFollowUp,
  resetAutoFollowUpRuntimeState,
  shouldFinalizeStopAfterCurrent,
  stopAutoFollowUp,
} from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-lifecycle-helpers";
import {
  resolveAutoFollowUpSubmissionAttempt,
  submitAutoFollowUpDirective,
} from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-submission-helpers";
import {
  readAutoFollowUpEnabled,
  saveAutoFollowUpEnabled,
} from "@/app/composition/dashboard/runtime/dashboard-storage";

interface UseDashboardAutoFollowUpLifecycleParams {
  autoFollowUpEnabled: boolean;
  autoFollowUpRetryAfterMsRef: MutableRefObject<number>;
  autoFollowUpStopAfterCurrentRef: MutableRefObject<boolean>;
  autoFollowUpSubmittedKeysRef: MutableRefObject<Set<string>>;
  autoFollowUpSubmittingRef: MutableRefObject<boolean>;
  compoundFollowUpQueryIsFetching: boolean;
  compoundFollowUpSuggestion: DashboardCompoundFollowUpSuggestion | null;
  followUpTargetWorkId: string;
  hasChiefTarget: boolean;
  isSubmitDirectivePending: boolean;
  normalizedWorkdir: string;
  setAutoFollowUpEnabled: (enabled: boolean) => void;
  setDirectiveMessage: (message: string) => void;
  submitDirective: (instruction: string) => Promise<{ directiveId: string }>;
}

export function useDashboardAutoFollowUpLifecycle({
  autoFollowUpEnabled,
  autoFollowUpRetryAfterMsRef,
  autoFollowUpStopAfterCurrentRef,
  autoFollowUpSubmittedKeysRef,
  autoFollowUpSubmittingRef,
  compoundFollowUpQueryIsFetching,
  compoundFollowUpSuggestion,
  followUpTargetWorkId,
  hasChiefTarget,
  isSubmitDirectivePending,
  normalizedWorkdir,
  setAutoFollowUpEnabled,
  setDirectiveMessage,
  submitDirective,
}: UseDashboardAutoFollowUpLifecycleParams) {
  const setAutoFollowUpEnabledForCurrentWorkdir = useCallback(
    (enabled: boolean) => {
      setAutoFollowUpEnabled(enabled);
      saveAutoFollowUpEnabled(normalizedWorkdir, enabled);
    },
    [normalizedWorkdir, setAutoFollowUpEnabled],
  );

  useEffect(() => {
    setAutoFollowUpEnabled(readAutoFollowUpEnabled(normalizedWorkdir));
    resetAutoFollowUpRuntimeState({
      autoFollowUpRetryAfterMsRef,
      autoFollowUpStopAfterCurrentRef,
      autoFollowUpSubmittedKeysRef,
      autoFollowUpSubmittingRef,
    });
  }, [
    autoFollowUpRetryAfterMsRef,
    autoFollowUpStopAfterCurrentRef,
    autoFollowUpSubmittedKeysRef,
    autoFollowUpSubmittingRef,
    normalizedWorkdir,
    setAutoFollowUpEnabled,
  ]);

  useEffect(() => {
    resetAutoFollowUpRuntimeState({
      autoFollowUpRetryAfterMsRef,
      autoFollowUpStopAfterCurrentRef,
      autoFollowUpSubmittedKeysRef,
      autoFollowUpSubmittingRef,
    });
  }, [
    autoFollowUpRetryAfterMsRef,
    autoFollowUpStopAfterCurrentRef,
    autoFollowUpSubmittedKeysRef,
    autoFollowUpSubmittingRef,
    followUpTargetWorkId,
  ]);

  useEffect(() => {
    if (!autoFollowUpEnabled) {
      return;
    }
    if (!normalizedWorkdir) {
      setAutoFollowUpEnabled(false);
      return;
    }
    if (autoFollowUpStopAfterCurrentRef.current) {
      if (
        shouldFinalizeStopAfterCurrent({
          autoFollowUpStopAfterCurrentRef,
          autoFollowUpSubmittingRef,
          isSubmitDirectivePending,
        })
      ) {
        stopAutoFollowUp({
          autoFollowUpRetryAfterMsRef,
          autoFollowUpStopAfterCurrentRef,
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
        autoFollowUpRetryAfterMsRef,
        autoFollowUpSubmittedKeysRef,
        autoFollowUpSubmittingRef,
      },
    );
    if (!submissionAttempt) {
      return;
    }

    void submitAutoFollowUpDirective({
      attempt: submissionAttempt,
      autoFollowUpRetryAfterMsRef,
      autoFollowUpStopAfterCurrentRef,
      autoFollowUpSubmittedKeysRef,
      autoFollowUpSubmittingRef,
      followUpTargetWorkId,
      setAutoFollowUpEnabledForCurrentWorkdir,
      setDirectiveMessage,
      submitDirective,
    });
  }, [
    autoFollowUpEnabled,
    autoFollowUpRetryAfterMsRef,
    autoFollowUpStopAfterCurrentRef,
    autoFollowUpSubmittedKeysRef,
    autoFollowUpSubmittingRef,
    compoundFollowUpQueryIsFetching,
    compoundFollowUpSuggestion,
    followUpTargetWorkId,
    hasChiefTarget,
    isSubmitDirectivePending,
    normalizedWorkdir,
    setAutoFollowUpEnabled,
    setAutoFollowUpEnabledForCurrentWorkdir,
    setDirectiveMessage,
    submitDirective,
  ]);

  const onToggleAutoFollowUp = useCallback(() => {
    if (autoFollowUpEnabled) {
      if (isSubmitDirectivePending || autoFollowUpSubmittingRef.current) {
        autoFollowUpStopAfterCurrentRef.current = true;
        setDirectiveMessage("현재 진행 중인 후속 실행이 끝나면 자동 연쇄 실행을 중지합니다.");
        return;
      }

      stopAutoFollowUp({
        autoFollowUpRetryAfterMsRef,
        autoFollowUpStopAfterCurrentRef,
        message: "후속 자동 연쇄 실행을 중지했습니다.",
        setAutoFollowUpEnabledForCurrentWorkdir,
        setDirectiveMessage,
      });
      return;
    }

    if (!hasChiefTarget) {
      setDirectiveMessage("자동 후속 실행 전 orchestrator 에이전트를 최소 1명 생성해 주세요.");
      return;
    }

    enableAutoFollowUp({
      autoFollowUpRetryAfterMsRef,
      autoFollowUpStopAfterCurrentRef,
      autoFollowUpSubmittedKeysRef,
      setAutoFollowUpEnabledForCurrentWorkdir,
      setDirectiveMessage,
    });
  }, [
    autoFollowUpEnabled,
    autoFollowUpRetryAfterMsRef,
    autoFollowUpStopAfterCurrentRef,
    autoFollowUpSubmittedKeysRef,
    autoFollowUpSubmittingRef,
    hasChiefTarget,
    isSubmitDirectivePending,
    setAutoFollowUpEnabledForCurrentWorkdir,
    setDirectiveMessage,
  ]);

  return {
    onToggleAutoFollowUp,
  };
}
