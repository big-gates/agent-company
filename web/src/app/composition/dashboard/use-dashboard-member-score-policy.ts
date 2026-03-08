import { useEffect, useState } from "react";
import { useMutation, type QueryClient } from "@tanstack/react-query";

import {
  applyRuntimeMemberScorePolicy,
  approveRuntimeMemberScorePolicy,
  previewRuntimeMemberScorePolicy,
  rollbackRuntimeMemberScorePolicy,
} from "@/features/runtime-control/api/runtime-api";
import type {
  RuntimeMemberScorePolicy,
  RuntimeMemberScorePolicyApplyResponse,
  RuntimeMemberScorePolicyApproveResponse,
  RuntimeMemberScorePolicyPreviewResponse,
  RuntimeMemberScorePolicyRollbackResponse,
} from "@/features/runtime-control/model/runtime-types";
import { queryKeys } from "@/shared/api/query-keys";

type UseDashboardMemberScorePolicyParams = {
  normalizedWorkdir: string;
  queryClient: QueryClient;
  setDirectiveMessage: (message: string) => void;
  toUiErrorMessage: (error: unknown, fallback: string) => string;
};

export function useDashboardMemberScorePolicy({
  normalizedWorkdir,
  queryClient,
  setDirectiveMessage,
  toUiErrorMessage,
}: UseDashboardMemberScorePolicyParams) {
  const [memberScorePolicyPreviewResult, setMemberScorePolicyPreviewResult] =
    useState<RuntimeMemberScorePolicyPreviewResponse | null>(null);
  const [memberScorePolicyApproveResult, setMemberScorePolicyApproveResult] =
    useState<RuntimeMemberScorePolicyApproveResponse | null>(null);
  const [memberScorePolicyApplyResult, setMemberScorePolicyApplyResult] =
    useState<RuntimeMemberScorePolicyApplyResponse | null>(null);
  const [memberScorePolicyRollbackResult, setMemberScorePolicyRollbackResult] =
    useState<RuntimeMemberScorePolicyRollbackResponse | null>(null);

  useEffect(() => {
    setMemberScorePolicyPreviewResult(null);
    setMemberScorePolicyApproveResult(null);
    setMemberScorePolicyApplyResult(null);
    setMemberScorePolicyRollbackResult(null);
  }, [normalizedWorkdir]);

  const previewMemberScorePolicyMutation = useMutation({
    mutationFn: (policy?: RuntimeMemberScorePolicy) =>
      previewRuntimeMemberScorePolicy({
        workdir: normalizedWorkdir,
        policy,
      }),
    onSuccess: (response) => {
      setMemberScorePolicyPreviewResult(response);
      setDirectiveMessage(
        `추천 정책 드라이런 완료 (Δ ${response.recommendationDistanceBefore} -> ${response.recommendationDistanceAfter})`,
      );
    },
    onError: (error) => {
      setDirectiveMessage(
        `추천 정책 드라이런 실패: ${toUiErrorMessage(error, "member score dry-run 중 오류가 발생했습니다.")}`,
      );
    },
  });

  const approveMemberScorePolicyMutation = useMutation({
    mutationFn: (policy?: RuntimeMemberScorePolicy) =>
      approveRuntimeMemberScorePolicy({
        workdir: normalizedWorkdir,
        policy,
      }),
    onSuccess: (response) => {
      setMemberScorePolicyApproveResult(response);
      setDirectiveMessage(
        `정책 승인 토큰 발급 완료: ${response.approvalId} (만료 ${response.approvalExpiresAt})`,
      );
    },
    onError: (error) => {
      setDirectiveMessage(
        `추천 정책 승인 실패: ${toUiErrorMessage(error, "member score approve 중 오류가 발생했습니다.")}`,
      );
    },
  });

  const applyMemberScorePolicyMutation = useMutation({
    mutationFn: (payload: { policy?: RuntimeMemberScorePolicy; approvalId?: string }) =>
      applyRuntimeMemberScorePolicy({
        workdir: normalizedWorkdir,
        policy: payload.policy,
        approvalId: payload.approvalId,
      }),
    onSuccess: (response) => {
      setMemberScorePolicyApplyResult(response);
      setDirectiveMessage(
        `추천 member score 정책 적용 완료 (Δ ${response.recommendationDistanceBefore} -> ${response.recommendationDistanceAfter})`,
      );
      void queryClient.invalidateQueries({
        queryKey: queryKeys.runtime.metrics(normalizedWorkdir || "none", 1200),
      });
    },
    onError: (error) => {
      setDirectiveMessage(
        `추천 정책 적용 실패: ${toUiErrorMessage(error, "member score 정책 적용 중 오류가 발생했습니다.")}`,
      );
    },
  });

  const rollbackMemberScorePolicyMutation = useMutation({
    mutationFn: (note?: string) =>
      rollbackRuntimeMemberScorePolicy({
        workdir: normalizedWorkdir,
        note,
      }),
    onSuccess: (response) => {
      setMemberScorePolicyRollbackResult(response);
      setDirectiveMessage(
        `member score 정책 롤백 완료 (Δ ${response.recommendationDistanceBefore} -> ${response.recommendationDistanceAfter})`,
      );
      void queryClient.invalidateQueries({
        queryKey: queryKeys.runtime.metrics(normalizedWorkdir || "none", 1200),
      });
    },
    onError: (error) => {
      setDirectiveMessage(
        `정책 롤백 실패: ${toUiErrorMessage(error, "member score 롤백 중 오류가 발생했습니다.")}`,
      );
    },
  });

  return {
    applyMemberScorePolicyMutation,
    approveMemberScorePolicyMutation,
    memberScorePolicyApplyResult,
    memberScorePolicyApproveResult,
    memberScorePolicyPreviewResult,
    memberScorePolicyRollbackResult,
    previewMemberScorePolicyMutation,
    rollbackMemberScorePolicyMutation,
  };
}
