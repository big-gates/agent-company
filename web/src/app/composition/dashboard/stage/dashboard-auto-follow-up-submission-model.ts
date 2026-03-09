import type { DashboardCompoundFollowUpSuggestion } from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-model";
import type { AutoFollowUpRuntimeRefs } from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-lifecycle-helpers";

export type AutoFollowUpSubmissionAttempt = {
  followUpSuggestion: DashboardCompoundFollowUpSuggestion;
  submissionKey: string;
};

export interface ResolveAutoFollowUpSubmissionAttemptParams {
  compoundFollowUpQueryIsFetching: boolean;
  compoundFollowUpSuggestion: DashboardCompoundFollowUpSuggestion | null;
  followUpTargetWorkId: string;
  hasChiefTarget: boolean;
  isSubmitDirectivePending: boolean;
  nowMs: number;
}

export interface SubmitAutoFollowUpDirectiveParams {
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
