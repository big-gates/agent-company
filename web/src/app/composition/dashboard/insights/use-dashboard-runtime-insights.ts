import { useQuery } from "@tanstack/react-query";

import { memberScorePolicyDistance } from "@/app/composition/dashboard/insights/dashboard-member-score";
import {
  getAgentHeatmap,
  getCycleCompletion,
  getDirectiveHistory,
  getExperienceStats,
  getExperienceTimeline,
  getNextDirectiveSuggestion,
  getRuntimeMetrics,
} from "@/features/runtime-control/api/runtime-api";

type UseDashboardRuntimeInsightsParams = {
  normalizedWorkdir: string;
};

export function useDashboardRuntimeInsights({
  normalizedWorkdir,
}: UseDashboardRuntimeInsightsParams) {
  const runtimeMetricsQuery = useQuery({
    queryKey: ["runtime", "metrics", normalizedWorkdir || "none", 1200],
    queryFn: () => getRuntimeMetrics(normalizedWorkdir, { limit: 1200 }),
    enabled: !!normalizedWorkdir,
    staleTime: 5_000,
    refetchInterval: 30_000,
  });

  const experienceStatsQuery = useQuery({
    queryKey: ["runtime", "experience-stats", normalizedWorkdir || "none"],
    queryFn: () => getExperienceStats(normalizedWorkdir),
    enabled: !!normalizedWorkdir,
    staleTime: 30_000,
    refetchInterval: 60_000,
  });

  const experienceTimelineQuery = useQuery({
    queryKey: ["runtime", "experience-timeline", normalizedWorkdir || "none"],
    queryFn: () => getExperienceTimeline(normalizedWorkdir, 30),
    enabled: !!normalizedWorkdir,
    staleTime: 30_000,
    refetchInterval: 60_000,
  });

  const nextDirectiveSuggestionQuery = useQuery({
    queryKey: ["runtime", "next-directive-suggestion", normalizedWorkdir || "none"],
    queryFn: () => getNextDirectiveSuggestion(normalizedWorkdir),
    enabled: !!normalizedWorkdir,
    staleTime: 30_000,
    refetchInterval: 60_000,
  });

  const agentHeatmapQuery = useQuery({
    queryKey: ["runtime", "agent-heatmap", normalizedWorkdir || "none"],
    queryFn: () => getAgentHeatmap(normalizedWorkdir),
    enabled: !!normalizedWorkdir,
    staleTime: 60_000,
    refetchInterval: 120_000,
  });

  const cycleCompletionQuery = useQuery({
    queryKey: ["runtime", "cycle-completion", normalizedWorkdir || "none"],
    queryFn: () => getCycleCompletion(normalizedWorkdir),
    enabled: !!normalizedWorkdir,
    staleTime: 30_000,
    refetchInterval: 30_000,
  });

  const directiveHistoryQuery = useQuery({
    queryKey: ["runtime", "directive-history", normalizedWorkdir || "none"],
    queryFn: () => getDirectiveHistory(normalizedWorkdir),
    enabled: !!normalizedWorkdir,
    staleTime: 60_000,
    refetchInterval: 60_000,
  });

  const memberScoreTuning = runtimeMetricsQuery.data?.memberScoreTuning;

  return {
    agentHeatmap: agentHeatmapQuery.data,
    contextWarnings: runtimeMetricsQuery.data?.contextWarnings ?? [],
    cycleCompletion: cycleCompletionQuery.data,
    directiveHistory: directiveHistoryQuery.data,
    experienceStats: experienceStatsQuery.data,
    experienceTimeline: experienceTimelineQuery.data,
    memberScoreRecommendationDistance: memberScoreTuning
      ? memberScorePolicyDistance(memberScoreTuning.current, memberScoreTuning.recommended)
      : null,
    memberScoreTuning,
    nextDirectiveSuggestionText: nextDirectiveSuggestionQuery.data?.hasSuggestion
      ? nextDirectiveSuggestionQuery.data.suggestedNextDirective ?? null
      : null,
    stageInputTokenSummaries: runtimeMetricsQuery.data?.stageInputTokens ?? [],
    stageTokenCalibrationSummaries: runtimeMetricsQuery.data?.stageTokenCalibration ?? [],
  };
}
