import { useEffect, useState } from "react";

import type {
  RuntimeMemberScorePolicyApplyResponse,
  RuntimeMemberScorePolicyApproveResponse,
  RuntimeMemberScorePolicyPreviewResponse,
  RuntimeMemberScorePolicyRollbackResponse,
} from "@/features/runtime-control/model/runtime-types";

export function useDashboardMemberScorePolicyState(normalizedWorkdir: string) {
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

  return {
    memberScorePolicyApplyResult,
    memberScorePolicyApproveResult,
    memberScorePolicyPreviewResult,
    memberScorePolicyRollbackResult,
    setMemberScorePolicyApplyResult,
    setMemberScorePolicyApproveResult,
    setMemberScorePolicyPreviewResult,
    setMemberScorePolicyRollbackResult,
  };
}
