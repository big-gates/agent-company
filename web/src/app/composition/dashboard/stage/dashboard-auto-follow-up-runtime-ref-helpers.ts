export type AutoFollowUpRuntimeRefs = {
  autoFollowUpRetryAfterMsRef: { current: number };
  autoFollowUpStopAfterCurrentRef: { current: boolean };
  autoFollowUpSubmittedKeysRef: { current: Set<string> };
  autoFollowUpSubmittingRef: { current: boolean };
};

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

export function buildAutoFollowUpSubmissionKey(
  followUpTargetWorkId: string,
  directiveDraft: string,
) {
  return [followUpTargetWorkId, directiveDraft].join("::");
}
