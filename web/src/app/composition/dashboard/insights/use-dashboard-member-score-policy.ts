import { useMutation, type QueryClient } from "@tanstack/react-query";

import {
  buildDashboardMemberScoreApplySuccessMessage,
  buildDashboardMemberScoreApproveSuccessMessage,
  buildDashboardMemberScoreErrorMessage,
  buildDashboardMemberScorePreviewSuccessMessage,
  buildDashboardMemberScoreRollbackSuccessMessage,
  invalidateDashboardMemberScoreMetrics,
} from "@/app/composition/dashboard/insights/dashboard-member-score-policy-helpers";
import { useDashboardMemberScorePolicyState } from "@/app/composition/dashboard/insights/use-dashboard-member-score-policy-state";
import {
  applyRuntimeMemberScorePolicy,
  approveRuntimeMemberScorePolicy,
  previewRuntimeMemberScorePolicy,
  rollbackRuntimeMemberScorePolicy,
} from "@/features/runtime-control/api/runtime-api";
import type { RuntimeMemberScorePolicy } from "@/features/runtime-control/model/runtime-types";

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
  const memberScorePolicyState = useDashboardMemberScorePolicyState(normalizedWorkdir);

  const previewMemberScorePolicyMutation = useMutation({
    mutationFn: (policy?: RuntimeMemberScorePolicy) =>
      previewRuntimeMemberScorePolicy({
        workdir: normalizedWorkdir,
        policy,
      }),
    onSuccess: (response) => {
      memberScorePolicyState.setMemberScorePolicyPreviewResult(response);
      setDirectiveMessage(buildDashboardMemberScorePreviewSuccessMessage(response));
    },
    onError: (error) => {
      setDirectiveMessage(buildDashboardMemberScoreErrorMessage({
        actionLabel: "추천 정책 드라이런 실패",
        error,
        fallback: "member score dry-run 중 오류가 발생했습니다.",
        toUiErrorMessage,
      }));
    },
  });

  const approveMemberScorePolicyMutation = useMutation({
    mutationFn: (policy?: RuntimeMemberScorePolicy) =>
      approveRuntimeMemberScorePolicy({
        workdir: normalizedWorkdir,
        policy,
      }),
    onSuccess: (response) => {
      memberScorePolicyState.setMemberScorePolicyApproveResult(response);
      setDirectiveMessage(buildDashboardMemberScoreApproveSuccessMessage(response));
    },
    onError: (error) => {
      setDirectiveMessage(buildDashboardMemberScoreErrorMessage({
        actionLabel: "추천 정책 승인 실패",
        error,
        fallback: "member score approve 중 오류가 발생했습니다.",
        toUiErrorMessage,
      }));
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
      memberScorePolicyState.setMemberScorePolicyApplyResult(response);
      setDirectiveMessage(buildDashboardMemberScoreApplySuccessMessage(response));
      void invalidateDashboardMemberScoreMetrics({
        normalizedWorkdir,
        queryClient,
      });
    },
    onError: (error) => {
      setDirectiveMessage(buildDashboardMemberScoreErrorMessage({
        actionLabel: "추천 정책 적용 실패",
        error,
        fallback: "member score 정책 적용 중 오류가 발생했습니다.",
        toUiErrorMessage,
      }));
    },
  });

  const rollbackMemberScorePolicyMutation = useMutation({
    mutationFn: (note?: string) =>
      rollbackRuntimeMemberScorePolicy({
        workdir: normalizedWorkdir,
        note,
      }),
    onSuccess: (response) => {
      memberScorePolicyState.setMemberScorePolicyRollbackResult(response);
      setDirectiveMessage(buildDashboardMemberScoreRollbackSuccessMessage(response));
      void invalidateDashboardMemberScoreMetrics({
        normalizedWorkdir,
        queryClient,
      });
    },
    onError: (error) => {
      setDirectiveMessage(buildDashboardMemberScoreErrorMessage({
        actionLabel: "정책 롤백 실패",
        error,
        fallback: "member score 롤백 중 오류가 발생했습니다.",
        toUiErrorMessage,
      }));
    },
  });

  return {
    applyMemberScorePolicyMutation,
    approveMemberScorePolicyMutation,
    memberScorePolicyApplyResult: memberScorePolicyState.memberScorePolicyApplyResult,
    memberScorePolicyApproveResult: memberScorePolicyState.memberScorePolicyApproveResult,
    memberScorePolicyPreviewResult: memberScorePolicyState.memberScorePolicyPreviewResult,
    memberScorePolicyRollbackResult: memberScorePolicyState.memberScorePolicyRollbackResult,
    previewMemberScorePolicyMutation,
    rollbackMemberScorePolicyMutation,
  };
}
