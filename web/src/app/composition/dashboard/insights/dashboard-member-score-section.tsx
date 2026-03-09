import type {
  RuntimeMemberScorePolicyApplyResponse,
  RuntimeMemberScorePolicyApproveResponse,
  RuntimeMemberScorePolicyPreviewResponse,
  RuntimeMemberScorePolicyRollbackResponse,
  RuntimeMemberScoreTuningSummary,
} from "@/features/runtime-control/model/runtime-types";
import {
  DashboardMemberScoreActionBar,
  DashboardMemberScoreSummary,
} from "@/app/composition/dashboard/insights/dashboard-member-score-sections";

interface DashboardMemberScoreSectionProps {
  canApplyMemberScorePolicy: boolean;
  canApproveMemberScorePolicy: boolean;
  canPreviewMemberScorePolicy: boolean;
  canRollbackMemberScorePolicy: boolean;
  isApplyMemberScorePolicyPending: boolean;
  isApproveMemberScorePolicyPending: boolean;
  isPreviewMemberScorePolicyPending: boolean;
  isRollbackMemberScorePolicyPending: boolean;
  memberScorePolicyApplyResult: RuntimeMemberScorePolicyApplyResponse | null;
  memberScorePolicyApproveResult: RuntimeMemberScorePolicyApproveResponse | null;
  memberScorePolicyPreviewResult: RuntimeMemberScorePolicyPreviewResponse | null;
  memberScorePolicyRollbackResult: RuntimeMemberScorePolicyRollbackResponse | null;
  memberScoreRecommendationDistance: number | null;
  memberScoreTuning?: RuntimeMemberScoreTuningSummary;
  onApplyMemberScorePolicy: () => void;
  onApproveMemberScorePolicy: () => void;
  onPreviewMemberScorePolicy: () => void;
  onRollbackMemberScorePolicy: () => void;
}

export function DashboardMemberScoreSection({
  canApplyMemberScorePolicy,
  canApproveMemberScorePolicy,
  canPreviewMemberScorePolicy,
  canRollbackMemberScorePolicy,
  isApplyMemberScorePolicyPending,
  isApproveMemberScorePolicyPending,
  isPreviewMemberScorePolicyPending,
  isRollbackMemberScorePolicyPending,
  memberScorePolicyApplyResult,
  memberScorePolicyApproveResult,
  memberScorePolicyPreviewResult,
  memberScorePolicyRollbackResult,
  memberScoreRecommendationDistance,
  memberScoreTuning,
  onApplyMemberScorePolicy,
  onApproveMemberScorePolicy,
  onPreviewMemberScorePolicy,
  onRollbackMemberScorePolicy,
}: DashboardMemberScoreSectionProps) {
  return (
    <div
      style={{
        marginTop: "10px",
        paddingTop: "10px",
        borderTop: "1px solid rgba(148, 163, 184, 0.18)",
      }}
    >
      <DashboardMemberScoreActionBar
        canApplyMemberScorePolicy={canApplyMemberScorePolicy}
        canApproveMemberScorePolicy={canApproveMemberScorePolicy}
        canPreviewMemberScorePolicy={canPreviewMemberScorePolicy}
        canRollbackMemberScorePolicy={canRollbackMemberScorePolicy}
        isApplyMemberScorePolicyPending={isApplyMemberScorePolicyPending}
        isApproveMemberScorePolicyPending={isApproveMemberScorePolicyPending}
        isPreviewMemberScorePolicyPending={isPreviewMemberScorePolicyPending}
        isRollbackMemberScorePolicyPending={isRollbackMemberScorePolicyPending}
        memberScoreTuning={memberScoreTuning}
        onApplyMemberScorePolicy={onApplyMemberScorePolicy}
        onApproveMemberScorePolicy={onApproveMemberScorePolicy}
        onPreviewMemberScorePolicy={onPreviewMemberScorePolicy}
        onRollbackMemberScorePolicy={onRollbackMemberScorePolicy}
      />
      <DashboardMemberScoreSummary
        memberScorePolicyApplyResult={memberScorePolicyApplyResult}
        memberScorePolicyApproveResult={memberScorePolicyApproveResult}
        memberScorePolicyPreviewResult={memberScorePolicyPreviewResult}
        memberScorePolicyRollbackResult={memberScorePolicyRollbackResult}
        memberScoreRecommendationDistance={memberScoreRecommendationDistance}
        memberScoreTuning={memberScoreTuning}
      />
    </div>
  );
}
