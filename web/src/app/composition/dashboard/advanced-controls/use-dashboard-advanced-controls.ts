import { useEffect, useState } from "react";
import type { QueryClient } from "@tanstack/react-query";

import {
  DEFAULT_EXECUTION_SETTINGS,
  DEFAULT_SCALING_POLICY,
} from "@/app/composition/dashboard/advanced-controls/dashboard-defaults";
import type {
  RuntimeExecutionSettings,
  RuntimeScalingPolicy,
  RuntimeScalingPolicyResponse,
  RuntimeSettings,
} from "@/features/runtime-control/model/runtime-types";
import { useDashboardAdvancedControlMutations } from "./use-dashboard-advanced-control-mutations";

type UseDashboardAdvancedControlsParams = {
  normalizedWorkdir: string;
  queryClient: QueryClient;
  runtimeSettings: RuntimeSettings | undefined;
  scalingPolicyResponse: RuntimeScalingPolicyResponse | undefined;
  selectedGroupId: string;
  workdirs: string[];
  setDirectiveMessage: (message: string) => void;
  toUiErrorMessage: (error: unknown, fallback: string) => string;
};

export function useDashboardAdvancedControls({
  normalizedWorkdir,
  queryClient,
  runtimeSettings,
  scalingPolicyResponse,
  selectedGroupId,
  workdirs,
  setDirectiveMessage,
  toUiErrorMessage,
}: UseDashboardAdvancedControlsParams) {
  const [scalingPolicyDraft, setScalingPolicyDraft] =
    useState<RuntimeScalingPolicy>(DEFAULT_SCALING_POLICY);
  const [executionSettingsDraft, setExecutionSettingsDraft] =
    useState<RuntimeExecutionSettings>(DEFAULT_EXECUTION_SETTINGS);

  useEffect(() => {
    if (!scalingPolicyResponse?.policy) {
      return;
    }

    setScalingPolicyDraft(scalingPolicyResponse.policy);
  }, [scalingPolicyResponse]);

  useEffect(() => {
    if (!runtimeSettings?.execution) {
      return;
    }

    setExecutionSettingsDraft(runtimeSettings.execution);
  }, [runtimeSettings]);
  const {
    deleteAllRuntimeWorktreesMutation,
    deleteRuntimeWorktreeMutation,
    reconcileScalingMutation,
    saveExecutionSettingsMutation,
    saveScalingPolicyMutation,
  } = useDashboardAdvancedControlMutations({
    normalizedWorkdir,
    queryClient,
    runtimeSettings,
    selectedGroupId,
    setDirectiveMessage,
    setExecutionSettingsDraft,
    toUiErrorMessage,
    workdirs,
  });

  const resetExecutionSettingsDraft = () => {
    if (!runtimeSettings?.execution) {
      setExecutionSettingsDraft(DEFAULT_EXECUTION_SETTINGS);
      return;
    }

    setExecutionSettingsDraft(runtimeSettings.execution);
  };

  return {
    deleteAllRuntimeWorktreesMutation,
    deleteRuntimeWorktreeMutation,
    executionSettingsDraft,
    reconcileScalingMutation,
    resetExecutionSettingsDraft,
    saveExecutionSettingsMutation,
    saveScalingPolicyMutation,
    scalingPolicyDraft,
    setExecutionSettingsDraft,
    setScalingPolicyDraft,
  };
}
