import type {
  DashboardCompoundFollowUpSuggestion,
} from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-helpers";
import {
  scheduleAutoFollowUpRetry,
  shouldSkipAutoFollowUpSubmission,
  stopAutoFollowUp,
  type AutoFollowUpRuntimeRefs,
} from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-lifecycle-helpers";
import {
  isAutoFollowUpNonRetryableError,
  toUiErrorMessage,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-presentation";

type AutoFollowUpSubmissionAttempt = {
  followUpSuggestion: DashboardCompoundFollowUpSuggestion;
  submissionKey: string;
};

interface ResolveAutoFollowUpSubmissionAttemptParams {
  compoundFollowUpQueryIsFetching: boolean;
  compoundFollowUpSuggestion: DashboardCompoundFollowUpSuggestion | null;
  followUpTargetWorkId: string;
  hasChiefTarget: boolean;
  isSubmitDirectivePending: boolean;
  nowMs: number;
}

interface SubmitAutoFollowUpDirectiveParams {
  attempt: AutoFollowUpSubmissionAttempt;
  autoFollowUpRetryAfterMsRef: AutoFollowUpRuntimeRefs["autoFollowUpRetryAfterMsRef"];
  autoFollowUpStopAfterCurrentRef: AutoFollowUpRuntimeRefs["autoFollowUpStopAfterCurrentRef"];
  autoFollowUpSubmittedKeysRef: AutoFollowUpRuntimeRefs["autoFollowUpSubmittedKeysRef"];
  autoFollowUpSubmittingRef: AutoFollowUpRuntimeRefs["autoFollowUpSubmittingRef"];
  followUpTargetWorkId: string;
  setAutoFollowUpEnabledForCurrentWorkdir: (enabled: boolean) => void;
  setDirectiveMessage: (message: string) => void;
  submitDirective: (instruction: string) => Promise<{ directiveId: string }>;
}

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

export async function submitAutoFollowUpDirective({
  attempt,
  autoFollowUpRetryAfterMsRef,
  autoFollowUpStopAfterCurrentRef,
  autoFollowUpSubmittedKeysRef,
  autoFollowUpSubmittingRef,
  followUpTargetWorkId,
  setAutoFollowUpEnabledForCurrentWorkdir,
  setDirectiveMessage,
  submitDirective,
}: SubmitAutoFollowUpDirectiveParams) {
  autoFollowUpSubmittedKeysRef.current.add(attempt.submissionKey);
  autoFollowUpSubmittingRef.current = true;

  try {
    const response = await submitDirective(attempt.followUpSuggestion.directiveDraft);
    autoFollowUpRetryAfterMsRef.current = 0;
    setDirectiveMessage(
      `[자동 후속] ${followUpTargetWorkId} 후속 directive 등록 완료: ${response.directiveId}`,
    );
  } catch (error) {
    autoFollowUpSubmittedKeysRef.current.delete(attempt.submissionKey);
    const errorMessage = toUiErrorMessage(error, "directive 실행 오류");
    if (isAutoFollowUpNonRetryableError(errorMessage)) {
      stopAutoFollowUp({
        autoFollowUpRetryAfterMsRef,
        autoFollowUpStopAfterCurrentRef,
        message:
          `[자동 후속] 실행 실패: ${errorMessage} ` +
          "(비재시도 오류로 자동 연쇄 실행을 중지했습니다.)",
        setAutoFollowUpEnabledForCurrentWorkdir,
        setDirectiveMessage,
      });
      return;
    }

    scheduleAutoFollowUpRetry({
      autoFollowUpRetryAfterMsRef,
      errorMessage,
      setDirectiveMessage,
    });
  } finally {
    autoFollowUpSubmittingRef.current = false;
  }
}
