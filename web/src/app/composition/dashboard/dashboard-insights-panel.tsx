import type {
  AgentHeatmap,
  CycleCompletion,
  DirectiveHistory,
  ExperienceStats,
  ExperienceTimeline,
  RuntimeMemberScorePolicyApplyResponse,
  RuntimeMemberScorePolicyApproveResponse,
  RuntimeMemberScorePolicyPreviewResponse,
  RuntimeMemberScorePolicyRollbackResponse,
  RuntimeMemberScoreTuningSummary,
  RuntimeMetricsResponse,
} from "@/features/runtime-control/model/runtime-types";

import {
  DashboardAgentHeatmapSection,
  DashboardCycleCompletionSection,
  DashboardDirectiveHistorySection,
  DashboardExperienceAnalyticsSection,
  DashboardExperienceTimelineSection,
  DashboardInsightsKpiRow,
  DashboardInsightsMetricsSection,
  DashboardMemberScoreSection,
} from "./dashboard-insights-panel-sections";

interface DashboardInsightsPanelProps {
  inProgressTaskCount: number;
  inboxCount: number;
  completedTaskCount: number;
  stageInputTokenSummaries: RuntimeMetricsResponse["stageInputTokens"];
  stageTokenCalibrationSummaries: RuntimeMetricsResponse["stageTokenCalibration"];
  contextWarnings: RuntimeMetricsResponse["contextWarnings"];
  memberScoreTuning?: RuntimeMemberScoreTuningSummary;
  memberScoreRecommendationDistance: number | null;
  canPreviewMemberScorePolicy: boolean;
  isPreviewMemberScorePolicyPending: boolean;
  onPreviewMemberScorePolicy: () => void;
  canApproveMemberScorePolicy: boolean;
  isApproveMemberScorePolicyPending: boolean;
  onApproveMemberScorePolicy: () => void;
  canApplyMemberScorePolicy: boolean;
  isApplyMemberScorePolicyPending: boolean;
  onApplyMemberScorePolicy: () => void;
  canRollbackMemberScorePolicy: boolean;
  isRollbackMemberScorePolicyPending: boolean;
  onRollbackMemberScorePolicy: () => void;
  memberScorePolicyPreviewResult: RuntimeMemberScorePolicyPreviewResponse | null;
  memberScorePolicyApproveResult: RuntimeMemberScorePolicyApproveResponse | null;
  memberScorePolicyApplyResult: RuntimeMemberScorePolicyApplyResponse | null;
  memberScorePolicyRollbackResult: RuntimeMemberScorePolicyRollbackResponse | null;
  experienceStats?: ExperienceStats;
  agentHeatmap?: AgentHeatmap;
  cycleCompletion?: CycleCompletion;
  directiveHistory?: DirectiveHistory;
  experienceTimeline?: ExperienceTimeline;
}

export function DashboardInsightsPanel({
  inProgressTaskCount,
  inboxCount,
  completedTaskCount,
  stageInputTokenSummaries,
  stageTokenCalibrationSummaries,
  contextWarnings,
  memberScoreTuning,
  memberScoreRecommendationDistance,
  canPreviewMemberScorePolicy,
  isPreviewMemberScorePolicyPending,
  onPreviewMemberScorePolicy,
  canApproveMemberScorePolicy,
  isApproveMemberScorePolicyPending,
  onApproveMemberScorePolicy,
  canApplyMemberScorePolicy,
  isApplyMemberScorePolicyPending,
  onApplyMemberScorePolicy,
  canRollbackMemberScorePolicy,
  isRollbackMemberScorePolicyPending,
  onRollbackMemberScorePolicy,
  memberScorePolicyPreviewResult,
  memberScorePolicyApproveResult,
  memberScorePolicyApplyResult,
  memberScorePolicyRollbackResult,
  experienceStats,
  agentHeatmap,
  cycleCompletion,
  directiveHistory,
  experienceTimeline,
}: DashboardInsightsPanelProps) {
  return (
    <>
      <DashboardInsightsKpiRow
        completedTaskCount={completedTaskCount}
        contextWarnings={contextWarnings}
        inboxCount={inboxCount}
        inProgressTaskCount={inProgressTaskCount}
      />

      <section
        style={{
          marginTop: "10px",
          padding: "10px 12px",
          borderRadius: "12px",
          border: "1px solid rgba(148, 163, 184, 0.28)",
          background: "rgba(15, 23, 42, 0.35)",
        }}
      >
        <DashboardInsightsMetricsSection
          contextWarnings={contextWarnings}
          stageInputTokenSummaries={stageInputTokenSummaries}
          stageTokenCalibrationSummaries={stageTokenCalibrationSummaries}
        />

        <DashboardMemberScoreSection
          canApplyMemberScorePolicy={canApplyMemberScorePolicy}
          canApproveMemberScorePolicy={canApproveMemberScorePolicy}
          canPreviewMemberScorePolicy={canPreviewMemberScorePolicy}
          canRollbackMemberScorePolicy={canRollbackMemberScorePolicy}
          isApplyMemberScorePolicyPending={isApplyMemberScorePolicyPending}
          isApproveMemberScorePolicyPending={isApproveMemberScorePolicyPending}
          isPreviewMemberScorePolicyPending={isPreviewMemberScorePolicyPending}
          isRollbackMemberScorePolicyPending={isRollbackMemberScorePolicyPending}
          memberScorePolicyApplyResult={memberScorePolicyApplyResult}
          memberScorePolicyApproveResult={memberScorePolicyApproveResult}
          memberScorePolicyPreviewResult={memberScorePolicyPreviewResult}
          memberScorePolicyRollbackResult={memberScorePolicyRollbackResult}
          memberScoreRecommendationDistance={memberScoreRecommendationDistance}
          memberScoreTuning={memberScoreTuning}
          onApplyMemberScorePolicy={onApplyMemberScorePolicy}
          onApproveMemberScorePolicy={onApproveMemberScorePolicy}
          onPreviewMemberScorePolicy={onPreviewMemberScorePolicy}
          onRollbackMemberScorePolicy={onRollbackMemberScorePolicy}
        />

        <DashboardExperienceAnalyticsSection experienceStats={experienceStats} />
        <DashboardAgentHeatmapSection agentHeatmap={agentHeatmap} />
        <DashboardCycleCompletionSection cycleCompletion={cycleCompletion} />
        <DashboardDirectiveHistorySection directiveHistory={directiveHistory} />
        <DashboardExperienceTimelineSection experienceTimeline={experienceTimeline} />
      </section>
    </>
  );
}
