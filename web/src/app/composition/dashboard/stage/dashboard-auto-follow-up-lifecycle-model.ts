import type { DashboardCompoundFollowUpSuggestion } from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-model";
import type { AutoFollowUpRuntimeRefs } from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-lifecycle-helpers";

export interface DashboardAutoFollowUpLifecycleRuntimeParams {
  followUpTargetWorkId: string;
  normalizedWorkdir: string;
  runtimeRefs: AutoFollowUpRuntimeRefs;
  setAutoFollowUpEnabled: (enabled: boolean) => void;
}

export interface DashboardAutoFollowUpLifecycleControlParams {
  autoFollowUpEnabled: boolean;
  compoundFollowUpQueryIsFetching: boolean;
  compoundFollowUpSuggestion: DashboardCompoundFollowUpSuggestion | null;
  followUpTargetWorkId: string;
  hasChiefTarget: boolean;
  isSubmitDirectivePending: boolean;
  normalizedWorkdir: string;
  runtimeRefs: AutoFollowUpRuntimeRefs;
  setAutoFollowUpEnabledForCurrentWorkdir: (enabled: boolean) => void;
  setDirectiveMessage: (message: string) => void;
  submitDirective: (instruction: string) => Promise<{ directiveId: string }>;
}
