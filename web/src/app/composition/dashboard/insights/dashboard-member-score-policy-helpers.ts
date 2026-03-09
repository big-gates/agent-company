import type { QueryClient } from "@tanstack/react-query";

import type {
  RuntimeMemberScorePolicyApplyResponse,
  RuntimeMemberScorePolicyApproveResponse,
  RuntimeMemberScorePolicyPreviewResponse,
  RuntimeMemberScorePolicyRollbackResponse,
} from "@/features/runtime-control/model/runtime-types";
import { queryKeys } from "@/shared/api/query-keys";

export function buildDashboardMemberScorePreviewSuccessMessage(
  response: RuntimeMemberScorePolicyPreviewResponse,
) {
  return `추천 정책 드라이런 완료 (Δ ${response.recommendationDistanceBefore} -> ${response.recommendationDistanceAfter})`;
}

export function buildDashboardMemberScoreApproveSuccessMessage(
  response: RuntimeMemberScorePolicyApproveResponse,
) {
  return `정책 승인 토큰 발급 완료: ${response.approvalId} (만료 ${response.approvalExpiresAt})`;
}

export function buildDashboardMemberScoreApplySuccessMessage(
  response: RuntimeMemberScorePolicyApplyResponse,
) {
  return `추천 member score 정책 적용 완료 (Δ ${response.recommendationDistanceBefore} -> ${response.recommendationDistanceAfter})`;
}

export function buildDashboardMemberScoreRollbackSuccessMessage(
  response: RuntimeMemberScorePolicyRollbackResponse,
) {
  return `member score 정책 롤백 완료 (Δ ${response.recommendationDistanceBefore} -> ${response.recommendationDistanceAfter})`;
}

export function buildDashboardMemberScoreErrorMessage({
  actionLabel,
  error,
  fallback,
  toUiErrorMessage,
}: {
  actionLabel: string;
  error: unknown;
  fallback: string;
  toUiErrorMessage: (error: unknown, fallback: string) => string;
}) {
  return `${actionLabel}: ${toUiErrorMessage(error, fallback)}`;
}

export function invalidateDashboardMemberScoreMetrics({
  normalizedWorkdir,
  queryClient,
}: {
  normalizedWorkdir: string;
  queryClient: QueryClient;
}) {
  return queryClient.invalidateQueries({
    queryKey: queryKeys.runtime.metrics(normalizedWorkdir || "none", 1200),
  });
}
