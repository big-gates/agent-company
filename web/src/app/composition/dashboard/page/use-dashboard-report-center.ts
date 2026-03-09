import { useCallback, useMemo } from "react";

import {
  buildDashboardReportWorkdirOptions,
  resolveDashboardReportHubWorkdir,
} from "@/app/composition/dashboard/page/dashboard-report-center-helpers";
import { useDashboardReports } from "@/app/composition/dashboard/page/use-dashboard-reports";

type UseDashboardReportCenterParams = {
  normalizedWorkdir: string;
  runtimeSettingWorkdirs: string[] | undefined;
  setDirectiveMessage: (message: string) => void;
  workdirs: string[];
};

export function useDashboardReportCenter({
  normalizedWorkdir,
  runtimeSettingWorkdirs,
  setDirectiveMessage,
  workdirs,
}: UseDashboardReportCenterParams) {
  const reportWorkdirOptions = useMemo(
    () =>
      buildDashboardReportWorkdirOptions({
        normalizedWorkdir,
        runtimeSettingWorkdirs,
        workdirs,
      }),
    [normalizedWorkdir, runtimeSettingWorkdirs, workdirs],
  );

  const reports = useDashboardReports({
    normalizedWorkdir,
    reportWorkdirOptions,
  });

  const openReports = useCallback((workIds: string[]) => {
    const nextWorkdir = resolveDashboardReportHubWorkdir({
      normalizedWorkdir,
      reportWorkdirOptions,
    });
    if (!nextWorkdir) {
      setDirectiveMessage("먼저 워킹디렉토리를 선택해 주세요.");
      return;
    }

    reports.markReportWorkIdsAsSeen(normalizedWorkdir, workIds);
    reports.setReportHubWorkdir(nextWorkdir);
    reports.setIsReportHubOpen(true);
  }, [
    normalizedWorkdir,
    reportWorkdirOptions,
    reports,
    setDirectiveMessage,
  ]);

  return {
    ...reports,
    openReports,
    reportWorkdirOptions,
  };
}
