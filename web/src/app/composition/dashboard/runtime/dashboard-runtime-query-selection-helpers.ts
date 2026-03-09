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

export function resolveSelectedRuntimeChiefAgentId(
  selectedGroupId: string,
  groups: RuntimeOrgChartGroup[],
) {
  const selectedGroup =
    groups.find((group) => group.groupId === selectedGroupId && !!group.chiefAgentId) ??
    groups.find((group) => !!group.chiefAgentId);

  return selectedGroup?.chiefAgentId || "";
}
