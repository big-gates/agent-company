import type {
  DashboardCompoundFollowUpSuggestion,
} from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-helpers";

export type AutoFollowUpRuntimeRefs = {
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

export function stopAutoFollowUp({
  autoFollowUpRetryAfterMsRef,
  autoFollowUpStopAfterCurrentRef,
  setAutoFollowUpEnabledForCurrentWorkdir,
  setDirectiveMessage,
  message,
}: {
  autoFollowUpRetryAfterMsRef: AutoFollowUpRuntimeRefs["autoFollowUpRetryAfterMsRef"];
  autoFollowUpStopAfterCurrentRef: AutoFollowUpRuntimeRefs["autoFollowUpStopAfterCurrentRef"];
  message: string;
  setAutoFollowUpEnabledForCurrentWorkdir: (enabled: boolean) => void;
  setDirectiveMessage: (message: string) => void;
}) {
  autoFollowUpStopAfterCurrentRef.current = false;
  autoFollowUpRetryAfterMsRef.current = 0;
  setAutoFollowUpEnabledForCurrentWorkdir(false);
  setDirectiveMessage(message);
}

export function scheduleAutoFollowUpRetry({
  autoFollowUpRetryAfterMsRef,
  setDirectiveMessage,
  errorMessage,
}: {
  autoFollowUpRetryAfterMsRef: AutoFollowUpRuntimeRefs["autoFollowUpRetryAfterMsRef"];
  errorMessage: string;
  setDirectiveMessage: (message: string) => void;
}) {
  autoFollowUpRetryAfterMsRef.current = Date.now() + 10_000;
  setDirectiveMessage(`[자동 후속] 실행 실패: ${errorMessage} (10초 후 재시도)`);
}

export function enableAutoFollowUp({
  autoFollowUpRetryAfterMsRef,
  autoFollowUpStopAfterCurrentRef,
  autoFollowUpSubmittedKeysRef,
  setAutoFollowUpEnabledForCurrentWorkdir,
  setDirectiveMessage,
}: {
  autoFollowUpRetryAfterMsRef: AutoFollowUpRuntimeRefs["autoFollowUpRetryAfterMsRef"];
  autoFollowUpStopAfterCurrentRef: AutoFollowUpRuntimeRefs["autoFollowUpStopAfterCurrentRef"];
  autoFollowUpSubmittedKeysRef: AutoFollowUpRuntimeRefs["autoFollowUpSubmittedKeysRef"];
  setAutoFollowUpEnabledForCurrentWorkdir: (enabled: boolean) => void;
  setDirectiveMessage: (message: string) => void;
}) {
  autoFollowUpSubmittedKeysRef.current.clear();
  autoFollowUpStopAfterCurrentRef.current = false;
  autoFollowUpRetryAfterMsRef.current = 0;
  setAutoFollowUpEnabledForCurrentWorkdir(true);
  setDirectiveMessage("자동 연쇄 실행을 ON으로 전환했습니다. 후속 제안이 나오면 계속 자동 실행합니다.");
}
