import type { RuntimeOrgChartResponse, RuntimeSocketMessage } from "@/features/runtime-control/model/runtime-types";

export function buildRuntimeSubscriptionMessage(workdir: string) {
  return JSON.stringify({
    type: "runtime:subscribe",
    workdir,
  });
}

export function resolveSelectedChiefGroupId(
  groups: RuntimeOrgChartResponse["groups"],
  previous: string,
) {
  if (!groups.length) {
    return "";
  }
  if (previous && groups.some((group) => group.groupId === previous)) {
    return previous;
  }

  return groups.find((group) => !!group.chiefAgentId)?.groupId || groups[0]?.groupId || "";
}

export function shouldIncrementReportRefetchKey(
  message: Extract<RuntimeSocketMessage, { type: "runtime:log" }>,
  normalizedWorkdir: string,
) {
  return (
    message.payload.workdir === normalizedWorkdir &&
    message.payload.line.includes("[cycle-summary] 저장 완료")
  );
}

export function parseRuntimeProgressUpdate(
  message: Extract<RuntimeSocketMessage, { type: "runtime:log" }>,
  normalizedWorkdir: string,
) {
  if (
    message.payload.workdir !== normalizedWorkdir ||
    message.payload.stream !== "progress" ||
    !message.payload.line.startsWith("PROGRESS:")
  ) {
    return null;
  }

  const parts = message.payload.line.split(":");
  const pct = parts[1] ? parseInt(parts[1], 10) : Number.NaN;
  const workId = message.payload.workId ?? "";
  if (Number.isNaN(pct) || pct < 0 || pct > 100 || !workId) {
    return null;
  }

  return { pct, workId };
}
