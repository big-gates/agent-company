import type { RuntimeMemberScorePolicy } from "@/features/runtime-control/model/runtime-types";

export function memberScorePolicyDistance(
  current: RuntimeMemberScorePolicy,
  recommended: RuntimeMemberScorePolicy,
) {
  return (
    Math.abs(current.baseImplementationProfileBonus - recommended.baseImplementationProfileBonus) +
    Math.abs(current.backendMatchBonus - recommended.backendMatchBonus) +
    Math.abs(current.backendFallbackBonus - recommended.backendFallbackBonus) +
    Math.abs(current.ragMatchBonus - recommended.ragMatchBonus) +
    Math.abs(current.ragFallbackBonus - recommended.ragFallbackBonus) +
    Math.abs(current.frontendMatchBonus - recommended.frontendMatchBonus) +
    Math.abs(current.frontendFallbackBonus - recommended.frontendFallbackBonus) +
    Math.abs(current.qualityMatchBonus - recommended.qualityMatchBonus) +
    Math.abs(current.qualityFallbackBonus - recommended.qualityFallbackBonus) +
    Math.abs(current.highRiskBonus - recommended.highRiskBonus)
  );
}
