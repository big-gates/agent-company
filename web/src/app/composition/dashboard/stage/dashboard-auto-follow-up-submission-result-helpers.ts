import {
  scheduleAutoFollowUpRetry,
  stopAutoFollowUp,
} from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-lifecycle-helpers";
import type { SubmitAutoFollowUpDirectiveParams } from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-submission-model";
import {
  isAutoFollowUpNonRetryableError,
  toUiErrorMessage,
} from "@/app/composition/dashboard/runtime/dashboard-runtime-presentation";

function beginAutoFollowUpSubmission({
  autoFollowUpSubmittedKeysRef,
  autoFollowUpSubmittingRef,
  attempt,
}: Pick<
  SubmitAutoFollowUpDirectiveParams,
  "autoFollowUpSubmittedKeysRef" | "autoFollowUpSubmittingRef" | "attempt"
>) {
  autoFollowUpSubmittedKeysRef.current.add(attempt.submissionKey);
  autoFollowUpSubmittingRef.current = true;
}

function completeAutoFollowUpSubmission({
  autoFollowUpRetryAfterMsRef,
  directiveId,
  followUpTargetWorkId,
  setDirectiveMessage,
}: Pick<
  SubmitAutoFollowUpDirectiveParams,
  "autoFollowUpRetryAfterMsRef" | "followUpTargetWorkId" | "setDirectiveMessage"
> & { directiveId: string }) {
  autoFollowUpRetryAfterMsRef.current = 0;
  setDirectiveMessage(
    `[자동 후속] ${followUpTargetWorkId} 후속 directive 등록 완료: ${directiveId}`,
  );
}

function handleAutoFollowUpSubmissionError({
  attempt,
  autoFollowUpRetryAfterMsRef,
  autoFollowUpStopAfterCurrentRef,
  autoFollowUpSubmittedKeysRef,
  error,
  setAutoFollowUpEnabledForCurrentWorkdir,
  setDirectiveMessage,
}: Pick<
  SubmitAutoFollowUpDirectiveParams,
  | "attempt"
  | "autoFollowUpRetryAfterMsRef"
  | "autoFollowUpStopAfterCurrentRef"
  | "autoFollowUpSubmittedKeysRef"
  | "setAutoFollowUpEnabledForCurrentWorkdir"
  | "setDirectiveMessage"
> & { error: unknown }) {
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
  beginAutoFollowUpSubmission({
    attempt,
    autoFollowUpSubmittedKeysRef,
    autoFollowUpSubmittingRef,
  });

  try {
    const response = await submitDirective(attempt.followUpSuggestion.directiveDraft);
    completeAutoFollowUpSubmission({
      autoFollowUpRetryAfterMsRef,
      directiveId: response.directiveId,
      followUpTargetWorkId,
      setDirectiveMessage,
    });
  } catch (error) {
    handleAutoFollowUpSubmissionError({
      attempt,
      autoFollowUpRetryAfterMsRef,
      autoFollowUpStopAfterCurrentRef,
      autoFollowUpSubmittedKeysRef,
      error,
      setAutoFollowUpEnabledForCurrentWorkdir,
      setDirectiveMessage,
    });
  } finally {
    autoFollowUpSubmittingRef.current = false;
  }
}
