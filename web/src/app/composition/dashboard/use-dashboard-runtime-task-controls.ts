import { useState } from "react";
import { useMutation, type QueryClient } from "@tanstack/react-query";

import {
  deleteTask,
  pauseRuntime,
  pauseTask,
  resumeRuntime,
  resumeTask,
  retryTask,
} from "@/features/runtime-control/api/runtime-api";
import { queryKeys } from "@/shared/api/query-keys";

type UseDashboardRuntimeTaskControlsParams = {
  normalizedWorkdir: string;
  queryClient: QueryClient;
  setDirectiveMessage: (message: string) => void;
  toUiErrorMessage: (error: unknown, fallback: string) => string;
};

export function useDashboardRuntimeTaskControls({
  normalizedWorkdir,
  queryClient,
  setDirectiveMessage,
  toUiErrorMessage,
}: UseDashboardRuntimeTaskControlsParams) {
  const [runtimePaused, setRuntimePaused] = useState(false);

  const pauseRuntimeMutation = useMutation({
    mutationFn: () => pauseRuntime(normalizedWorkdir),
    onSuccess: () => setRuntimePaused(true),
  });

  const resumeRuntimeMutation = useMutation({
    mutationFn: () => resumeRuntime(normalizedWorkdir),
    onSuccess: () => setRuntimePaused(false),
  });

  const pauseTaskMutation = useMutation({
    mutationFn: (workId: string) => pauseTask(normalizedWorkdir, workId),
    onSuccess: (snapshot) => {
      queryClient.setQueryData(
        queryKeys.runtime.status(normalizedWorkdir || "none"),
        snapshot,
      );
    },
  });

  const resumeTaskMutation = useMutation({
    mutationFn: (workId: string) => resumeTask(normalizedWorkdir, workId),
    onSuccess: (snapshot) => {
      queryClient.setQueryData(
        queryKeys.runtime.status(normalizedWorkdir || "none"),
        snapshot,
      );
    },
  });

  const retryTaskMutation = useMutation({
    mutationFn: (workId: string) => retryTask(normalizedWorkdir, workId),
    onSuccess: (snapshot, workId) => {
      queryClient.setQueryData(
        queryKeys.runtime.status(normalizedWorkdir || "none"),
        snapshot,
      );
      setDirectiveMessage(`blocked 재시도 요청 완료: ${workId}`);
    },
    onError: (error) => {
      setDirectiveMessage(
        `blocked 재시도 실패: ${toUiErrorMessage(error, "blocked 재시도 중 오류가 발생했습니다.")}`,
      );
    },
  });

  const deleteTaskMutation = useMutation({
    mutationFn: (workId: string) => deleteTask(normalizedWorkdir, workId),
    onSuccess: (snapshot, workId) => {
      queryClient.setQueryData(
        queryKeys.runtime.status(normalizedWorkdir || "none"),
        snapshot,
      );
      setDirectiveMessage(`task 삭제 완료: ${workId}`);
    },
    onError: (error) => {
      setDirectiveMessage(
        `task 삭제 실패: ${toUiErrorMessage(error, "task 삭제 중 오류가 발생했습니다.")}`,
      );
    },
  });

  return {
    deleteTaskMutation,
    pauseRuntimeMutation,
    pauseTaskMutation,
    resumeRuntimeMutation,
    resumeTaskMutation,
    retryTaskMutation,
    runtimePaused,
  };
}
