export {
  enableAutoFollowUp,
  scheduleAutoFollowUpRetry,
  shouldFinalizeStopAfterCurrent,
  shouldSkipAutoFollowUpSubmission,
  stopAutoFollowUp,
} from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-control-helpers";
export {
  buildAutoFollowUpSubmissionKey,
  resetAutoFollowUpRuntimeState,
  type AutoFollowUpRuntimeRefs,
} from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-runtime-ref-helpers";
