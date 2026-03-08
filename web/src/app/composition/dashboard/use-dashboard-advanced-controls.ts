import { useEffect, useState } from "react";
import { useMutation, type QueryClient } from "@tanstack/react-query";

import {
  DEFAULT_EXECUTION_SETTINGS,
  DEFAULT_SCALING_POLICY,
} from "@/app/composition/dashboard/dashboard-defaults";
import {
  deleteRuntimeWorktree,
  reconcileRuntimeScaling,
  saveRuntimeSettings,
  saveRuntimeScalingPolicy,
} from "@/features/runtime-control/api/runtime-api";
import type {
  RuntimeExecutionSettings,
  RuntimeScalingPolicy,
  RuntimeScalingPolicyResponse,
  RuntimeSettings,
} from "@/features/runtime-control/model/runtime-types";
import { queryKeys } from "@/shared/api/query-keys";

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

  const saveScalingPolicyMutation = useMutation({
    mutationFn: (policy: RuntimeScalingPolicy) =>
      saveRuntimeScalingPolicy({
        workdir: normalizedWorkdir,
        ...policy,
      }),
    onSuccess: () => {
      setDirectiveMessage("Capacity 정책을 저장했습니다.");
      void queryClient.invalidateQueries({
        queryKey: queryKeys.runtime.scalingPolicy(normalizedWorkdir),
      });
      void queryClient.invalidateQueries({
        queryKey: queryKeys.runtime.scalingStatus(normalizedWorkdir, selectedGroupId || "none"),
      });
    },
    onError: (error) => {
      setDirectiveMessage(
        `Capacity 정책 저장 실패: ${toUiErrorMessage(error, "정책 저장 중 오류가 발생했습니다.")}`,
      );
    },
  });

  const reconcileScalingMutation = useMutation({
    mutationFn: (reason: string) =>
      reconcileRuntimeScaling({
        workdir: normalizedWorkdir,
        chiefGroupId: selectedGroupId || undefined,
        reason,
      }),
    onSuccess: (result) => {
      setDirectiveMessage(`Capacity reconcile 완료: ${result.state}`);
      queryClient.setQueryData(
        queryKeys.runtime.scalingStatus(normalizedWorkdir, result.status.chiefGroupId),
        result.status,
      );
      void queryClient.invalidateQueries({
        queryKey: queryKeys.runtime.orgChart(normalizedWorkdir),
      });
      void queryClient.invalidateQueries({
        queryKey: queryKeys.agents.list(normalizedWorkdir),
      });
    },
    onError: (error) => {
      setDirectiveMessage(
        `Capacity reconcile 실패: ${toUiErrorMessage(error, "reconcile 중 오류가 발생했습니다.")}`,
      );
    },
  });

  const saveExecutionSettingsMutation = useMutation({
    mutationFn: (execution: RuntimeExecutionSettings) => {
      const mergedWorkdirs = Array.from(
        new Set(
          [
            ...(runtimeSettings?.workdirs ?? []),
            ...workdirs,
            normalizedWorkdir,
          ]
            .map((value) => value.trim())
            .filter((value) => value.length > 0),
        ),
      );
      const workdirToSave =
        runtimeSettings?.workdir?.trim() ||
        normalizedWorkdir ||
        mergedWorkdirs[0] ||
        null;

      return saveRuntimeSettings({
        workdir: workdirToSave,
        workdirs: mergedWorkdirs,
        execution,
      });
    },
    onSuccess: (saved) => {
      queryClient.setQueryData(["runtime", "settings"], saved);
      setExecutionSettingsDraft(saved.execution);
      setDirectiveMessage("실행 권한/타임아웃 설정을 저장했습니다.");
    },
    onError: (error) => {
      setDirectiveMessage(
        `실행 설정 저장 실패: ${toUiErrorMessage(error, "실행 설정 저장 중 오류가 발생했습니다.")}`,
      );
    },
  });

  const deleteRuntimeWorktreeMutation = useMutation({
    mutationFn: (key: string) =>
      deleteRuntimeWorktree({
        workdir: normalizedWorkdir,
        key,
      }),
    onSuccess: (response) => {
      setDirectiveMessage(response.message);
      void queryClient.invalidateQueries({
        queryKey: ["runtime", "worktrees", normalizedWorkdir || "none"],
      });
    },
    onError: (error) => {
      setDirectiveMessage(
        `작업 워크트리 삭제 실패: ${toUiErrorMessage(
          error,
          "작업 워크트리 삭제 중 오류가 발생했습니다.",
        )}`,
      );
    },
  });

  const deleteAllRuntimeWorktreesMutation = useMutation({
    mutationFn: () =>
      deleteRuntimeWorktree({
        workdir: normalizedWorkdir,
        all: true,
      }),
    onSuccess: (response) => {
      setDirectiveMessage(response.message);
      void queryClient.invalidateQueries({
        queryKey: ["runtime", "worktrees", normalizedWorkdir || "none"],
      });
    },
    onError: (error) => {
      setDirectiveMessage(
        `작업 워크트리 전체 삭제 실패: ${toUiErrorMessage(
          error,
          "작업 워크트리 전체 삭제 중 오류가 발생했습니다.",
        )}`,
      );
    },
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
