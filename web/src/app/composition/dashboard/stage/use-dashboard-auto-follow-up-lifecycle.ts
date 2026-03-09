import { useCallback } from "react";

import type { DashboardCompoundFollowUpSuggestion } from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-model";
import type { AutoFollowUpRuntimeRefs } from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-lifecycle-helpers";
import {
  type DashboardAutoFollowUpLifecycleControlParams,
  type DashboardAutoFollowUpLifecycleRuntimeParams,
} from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-lifecycle-model";
import {
  saveAutoFollowUpEnabled,
} from "@/app/composition/dashboard/runtime/dashboard-storage";
import { useDashboardAutoFollowUpRuntimeSync } from "@/app/composition/dashboard/stage/use-dashboard-auto-follow-up-runtime-sync";
import { useDashboardAutoFollowUpSubmissionEffect } from "@/app/composition/dashboard/stage/use-dashboard-auto-follow-up-submission-effect";
import { useDashboardAutoFollowUpToggle } from "@/app/composition/dashboard/stage/use-dashboard-auto-follow-up-toggle";

interface UseDashboardAutoFollowUpLifecycleParams {
  autoFollowUpEnabled: boolean;
  runtimeRefs: AutoFollowUpRuntimeRefs;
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
  runtimeRefs,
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

  const runtimeSyncParams: DashboardAutoFollowUpLifecycleRuntimeParams = {
    followUpTargetWorkId,
    normalizedWorkdir,
    runtimeRefs,
    setAutoFollowUpEnabled,
  };
  const lifecycleControlParams: DashboardAutoFollowUpLifecycleControlParams = {
    autoFollowUpEnabled,
    compoundFollowUpQueryIsFetching,
    compoundFollowUpSuggestion,
    followUpTargetWorkId,
    hasChiefTarget,
    isSubmitDirectivePending,
    normalizedWorkdir,
    runtimeRefs,
    setAutoFollowUpEnabledForCurrentWorkdir,
    setDirectiveMessage,
    submitDirective,
  };

  useDashboardAutoFollowUpRuntimeSync(runtimeSyncParams);
  useDashboardAutoFollowUpSubmissionEffect(lifecycleControlParams);
  const onToggleAutoFollowUp = useDashboardAutoFollowUpToggle(lifecycleControlParams);

  return {
    onToggleAutoFollowUp,
  };
}
