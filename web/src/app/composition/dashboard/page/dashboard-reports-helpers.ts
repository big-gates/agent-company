import {
  dedupeNonEmptyStrings,
  readSeenReportWorkIds,
  saveSeenReportWorkIds,
} from "@/app/composition/dashboard/runtime/dashboard-storage";

export function resolveDashboardSeenReportWorkIdsUpdate({
  previous,
  workIds,
  workdir,
}: {
  previous: Record<string, string[]>;
  workIds: string[];
  workdir: string;
}) {
  const normalizedWorkdir = workdir.trim();
  if (!normalizedWorkdir || workIds.length === 0) {
    return null;
  }

  const existing = previous[normalizedWorkdir] ?? readSeenReportWorkIds(normalizedWorkdir);
  const merged = dedupeNonEmptyStrings([...existing, ...workIds]);
  if (
    merged.length === existing.length &&
    merged.every((value, index) => value === existing[index])
  ) {
    return null;
  }

  saveSeenReportWorkIds(normalizedWorkdir, merged);
  return {
    normalizedWorkdir,
    merged,
  };
}

export function resolveDashboardSeenReportWorkdirState(
  previous: Record<string, string[]>,
  normalizedWorkdir: string,
) {
  if (previous[normalizedWorkdir]) {
    return previous;
  }

  return {
    ...previous,
    [normalizedWorkdir]: readSeenReportWorkIds(normalizedWorkdir),
  };
}

export function resolveDashboardReportHubWorkdirFallback({
  reportHubWorkdir,
  reportWorkdirOptions,
}: {
  reportHubWorkdir: string;
  reportWorkdirOptions: string[];
}) {
  if (reportHubWorkdir && reportWorkdirOptions.includes(reportHubWorkdir)) {
    return reportHubWorkdir;
  }

  return reportWorkdirOptions[0] ?? "";
}
