import { useCallback, useEffect, useState } from "react";

import {
  resolveDashboardReportHubWorkdirFallback,
  resolveDashboardSeenReportWorkdirState,
  resolveDashboardSeenReportWorkIdsUpdate,
} from "@/app/composition/dashboard/page/dashboard-reports-helpers";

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
    setSeenReportWorkIdsByWorkdir((previous) => {
      const update = resolveDashboardSeenReportWorkIdsUpdate({
        previous,
        workIds,
        workdir,
      });
      if (!update) {
        return previous;
      }

      return {
        ...previous,
        [update.normalizedWorkdir]: update.merged,
      };
    });
  }, []);

  useEffect(() => {
    if (!normalizedWorkdir) {
      setReportHubWorkdir("");
      return;
    }

    setReportHubWorkdir(normalizedWorkdir);
    setSeenReportWorkIdsByWorkdir((previous) =>
      resolveDashboardSeenReportWorkdirState(previous, normalizedWorkdir),
    );
  }, [normalizedWorkdir]);

  useEffect(() => {
    const nextReportHubWorkdir = resolveDashboardReportHubWorkdirFallback({
      reportHubWorkdir,
      reportWorkdirOptions,
    });
    if (nextReportHubWorkdir === reportHubWorkdir) {
      return;
    }

    setReportHubWorkdir(nextReportHubWorkdir);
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
