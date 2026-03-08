import { useCallback, useEffect, useState } from "react";

import {
  dedupeNonEmptyStrings,
  readSeenReportWorkIds,
  saveSeenReportWorkIds,
} from "@/app/composition/dashboard/dashboard-storage";

export type DashboardReportModalTask = {
  workdir: string;
  workId: string;
  title: string;
};

type UseDashboardReportsParams = {
  normalizedWorkdir: string;
  reportWorkdirOptions: string[];
};

export function useDashboardReports({
  normalizedWorkdir,
  reportWorkdirOptions,
}: UseDashboardReportsParams) {
  const [reportModalTask, setReportModalTask] = useState<DashboardReportModalTask | null>(null);
  const [isReportHubOpen, setIsReportHubOpen] = useState(false);
  const [reportHubWorkdir, setReportHubWorkdir] = useState("");
  const [seenReportWorkIdsByWorkdir, setSeenReportWorkIdsByWorkdir] = useState<
    Record<string, string[]>
  >({});
  const [reportRefetchKey, setReportRefetchKey] = useState(0);

  const markReportWorkIdsAsSeen = useCallback((workdir: string, workIds: string[]) => {
    const normalized = workdir.trim();
    if (!normalized || workIds.length === 0) {
      return;
    }

    setSeenReportWorkIdsByWorkdir((previous) => {
      const existing = previous[normalized] ?? readSeenReportWorkIds(normalized);
      const merged = dedupeNonEmptyStrings([...existing, ...workIds]);
      if (
        merged.length === existing.length &&
        merged.every((value, index) => value === existing[index])
      ) {
        return previous;
      }

      saveSeenReportWorkIds(normalized, merged);
      return {
        ...previous,
        [normalized]: merged,
      };
    });
  }, []);

  useEffect(() => {
    if (!normalizedWorkdir) {
      setReportHubWorkdir("");
      return;
    }

    setReportHubWorkdir(normalizedWorkdir);
    setSeenReportWorkIdsByWorkdir((previous) => {
      if (previous[normalizedWorkdir]) {
        return previous;
      }
      return {
        ...previous,
        [normalizedWorkdir]: readSeenReportWorkIds(normalizedWorkdir),
      };
    });
  }, [normalizedWorkdir]);

  useEffect(() => {
    if (reportHubWorkdir && reportWorkdirOptions.includes(reportHubWorkdir)) {
      return;
    }
    setReportHubWorkdir(reportWorkdirOptions[0] ?? "");
  }, [reportHubWorkdir, reportWorkdirOptions]);

  const incrementReportRefetchKey = useCallback(() => {
    setReportRefetchKey((value) => value + 1);
  }, []);

  return {
    currentSeenReportWorkIds: seenReportWorkIdsByWorkdir[normalizedWorkdir] ?? [],
    incrementReportRefetchKey,
    isReportHubOpen,
    markReportWorkIdsAsSeen,
    reportHubWorkdir,
    reportModalTask,
    reportRefetchKey,
    setIsReportHubOpen,
    setReportHubWorkdir,
    setReportModalTask,
  };
}
