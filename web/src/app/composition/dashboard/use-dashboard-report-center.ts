import { useCallback, useMemo } from "react";

import { dedupeNonEmptyStrings } from "@/app/composition/dashboard/dashboard-storage";
import { useDashboardReports } from "@/app/composition/dashboard/use-dashboard-reports";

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
      dedupeNonEmptyStrings([
        normalizedWorkdir,
        ...(runtimeSettingWorkdirs ?? []),
        ...workdirs,
      ]),
    [normalizedWorkdir, runtimeSettingWorkdirs, workdirs],
  );

  const reports = useDashboardReports({
    normalizedWorkdir,
    reportWorkdirOptions,
  });

  const openReports = useCallback((workIds: string[]) => {
    const nextWorkdir = normalizedWorkdir || reportWorkdirOptions[0] || "";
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
