import { ACTIVITY_HISTORY_LIMIT } from "@/app/composition/dashboard/advanced-controls/dashboard-defaults";
import type { RuntimeEvent } from "@/features/runtime-control/model/runtime-types";

export function mergeAgentActivityHistory(
  agentActivityHistoryMap: Record<string, RuntimeEvent[]>,
  agentId: string,
  roleName: string,
) {
  const historyFromId = agentActivityHistoryMap[agentId] ?? [];
  const historyFromRole = agentActivityHistoryMap[roleName] ?? [];

  return [...historyFromId, ...historyFromRole]
    .sort(
      (a, b) =>
        Date.parse(b.timestamp || "1970-01-01T00:00:00Z") -
        Date.parse(a.timestamp || "1970-01-01T00:00:00Z"),
    )
    .filter((event, index, array) => {
      if (index === 0) {
        return true;
      }

      const previous = array[index - 1];
      return !(previous.timestamp === event.timestamp && previous.message === event.message);
    })
    .slice(0, ACTIVITY_HISTORY_LIMIT);
}
