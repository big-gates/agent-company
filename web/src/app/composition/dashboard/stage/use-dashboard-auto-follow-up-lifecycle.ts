import { type MutableRefObject, useCallback, useEffect } from "react";

import type { DashboardCompoundFollowUpSuggestion } from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-helpers";
import {
  buildAutoFollowUpSubmissionKey,
  resetAutoFollowUpRuntimeState,
  shouldSkipAutoFollowUpSubmission,
} from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-lifecycle-helpers";
import {
  isAutoFollowUpNonRetryableError,
  toUiErrorMessage,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-presentation";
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
      if (!isSubmitDirectivePending && !autoFollowUpSubmittingRef.current) {
        autoFollowUpStopAfterCurrentRef.current = false;
        autoFollowUpRetryAfterMsRef.current = 0;
        setAutoFollowUpEnabledForCurrentWorkdir(false);
        setDirectiveMessage("현재 진행 중인 후속 실행 완료 후 자동 연쇄 실행을 중지했습니다.");
      }
      return;
    }
    if (!hasChiefTarget) {
      return;
    }
    if (
      shouldSkipAutoFollowUpSubmission(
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
          autoFollowUpSubmittingRef,
        },
      )
    ) {
      return;
    }

    const followUpSuggestion = compoundFollowUpSuggestion;
    if (!followUpSuggestion) {
      return;
    }

    const submissionKey = buildAutoFollowUpSubmissionKey(
      followUpTargetWorkId,
      followUpSuggestion.directiveDraft,
    );
    if (autoFollowUpSubmittedKeysRef.current.has(submissionKey)) {
      return;
    }

    autoFollowUpSubmittedKeysRef.current.add(submissionKey);
    autoFollowUpSubmittingRef.current = true;
    const activeWorkId = followUpTargetWorkId;
    void submitDirective(followUpSuggestion.directiveDraft)
      .then((response) => {
        autoFollowUpRetryAfterMsRef.current = 0;
        setDirectiveMessage(
          `[자동 후속] ${activeWorkId} 후속 directive 등록 완료: ${response.directiveId}`,
        );
      })
      .catch((error) => {
        autoFollowUpSubmittedKeysRef.current.delete(submissionKey);
        const errorMessage = toUiErrorMessage(error, "directive 실행 오류");
        if (isAutoFollowUpNonRetryableError(errorMessage)) {
          autoFollowUpRetryAfterMsRef.current = 0;
          autoFollowUpStopAfterCurrentRef.current = false;
          setAutoFollowUpEnabledForCurrentWorkdir(false);
          setDirectiveMessage(
            `[자동 후속] 실행 실패: ${errorMessage} (비재시도 오류로 자동 연쇄 실행을 중지했습니다.)`,
          );
          return;
        }

        autoFollowUpRetryAfterMsRef.current = Date.now() + 10_000;
        setDirectiveMessage(`[자동 후속] 실행 실패: ${errorMessage} (10초 후 재시도)`);
      })
      .finally(() => {
        autoFollowUpSubmittingRef.current = false;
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

      autoFollowUpStopAfterCurrentRef.current = false;
      autoFollowUpRetryAfterMsRef.current = 0;
      setAutoFollowUpEnabledForCurrentWorkdir(false);
      setDirectiveMessage("후속 자동 연쇄 실행을 중지했습니다.");
      return;
    }

    if (!hasChiefTarget) {
      setDirectiveMessage("자동 후속 실행 전 orchestrator 에이전트를 최소 1명 생성해 주세요.");
      return;
    }

    autoFollowUpSubmittedKeysRef.current.clear();
    autoFollowUpStopAfterCurrentRef.current = false;
    autoFollowUpRetryAfterMsRef.current = 0;
    setAutoFollowUpEnabledForCurrentWorkdir(true);
    setDirectiveMessage("자동 연쇄 실행을 ON으로 전환했습니다. 후속 제안이 나오면 계속 자동 실행합니다.");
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
