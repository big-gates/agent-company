import type { RuntimeOrgChartGroup } from "@/features/runtime-control/model/runtime-types";

export function hasRuntimeChiefTarget(groups: RuntimeOrgChartGroup[]) {
  return groups.some((group) => !!group.chiefAgentId);
}

export function resolveSelectedRuntimeGroupId(
  selectedChiefGroupId: string,
  groups: RuntimeOrgChartGroup[],
) {
  return (
    selectedChiefGroupId ||
    groups.find((group) => !!group.chiefAgentId)?.groupId ||
    groups[0]?.groupId ||
    ""
  );
}
