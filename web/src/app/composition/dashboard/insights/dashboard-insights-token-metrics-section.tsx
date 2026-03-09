import type { RuntimeMetricsResponse } from "@/features/runtime-control/model/runtime-types";

import { DashboardInsightsContextWarningPanel } from "@/app/composition/dashboard/insights/dashboard-insights-context-warning-panel";
import {
  DashboardInsightsStageInputTokenPanel,
  DashboardInsightsStageTokenCalibrationPanel,
} from "@/app/composition/dashboard/insights/dashboard-insights-stage-token-panels";

interface DashboardInsightsMetricsSectionProps {
  contextWarnings: RuntimeMetricsResponse["contextWarnings"];
  stageInputTokenSummaries: RuntimeMetricsResponse["stageInputTokens"];
  stageTokenCalibrationSummaries: RuntimeMetricsResponse["stageTokenCalibration"];
}

export function DashboardInsightsMetricsSection({
  contextWarnings,
  stageInputTokenSummaries,
  stageTokenCalibrationSummaries,
}: DashboardInsightsMetricsSectionProps) {
  return (
    <>
      <DashboardInsightsStageInputTokenPanel
        stageInputTokenSummaries={stageInputTokenSummaries}
      />
      <DashboardInsightsContextWarningPanel contextWarnings={contextWarnings} />
      <DashboardInsightsStageTokenCalibrationPanel
        stageTokenCalibrationSummaries={stageTokenCalibrationSummaries}
      />
    </>
  );
}
