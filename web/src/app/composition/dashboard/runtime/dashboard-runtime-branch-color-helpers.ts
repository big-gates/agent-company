import type { Agent } from "@/features/agent-management/model/types";

const BRANCH_COLORS = ["#818cf8", "#34d399", "#fbbf24", "#f87171", "#60a5fa", "#a78bfa"];

export function buildBranchColorMap(agents: Agent[] | undefined) {
  const groupIds = Array.from(new Set((agents ?? []).map((agent) => agent.groupId).filter(Boolean)));
  const colorMap: Record<string, string> = {};

  groupIds.forEach((groupId, index) => {
    const color = BRANCH_COLORS[index % BRANCH_COLORS.length];
    (agents ?? [])
      .filter((agent) => agent.groupId === groupId)
      .forEach((agent) => {
        colorMap[agent.id] = color;
      });
  });

  return colorMap;
}
