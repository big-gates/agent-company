import { dedupeNonEmptyStrings } from "@/app/composition/dashboard/runtime/dashboard-storage";

export function buildDashboardReportWorkdirOptions({
  normalizedWorkdir,
  runtimeSettingWorkdirs,
  workdirs,
}: {
  normalizedWorkdir: string;
  runtimeSettingWorkdirs: string[] | undefined;
  workdirs: string[];
}) {
  return dedupeNonEmptyStrings([
    normalizedWorkdir,
    ...(runtimeSettingWorkdirs ?? []),
    ...workdirs,
  ]);
}

export function resolveDashboardReportHubWorkdir({
  normalizedWorkdir,
  reportWorkdirOptions,
}: {
  normalizedWorkdir: string;
  reportWorkdirOptions: string[];
}) {
  return normalizedWorkdir || reportWorkdirOptions[0] || "";
}
