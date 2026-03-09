import type { Dispatch, SetStateAction } from "react";

import type { DashboardReportModalTask } from "@/app/composition/dashboard/page/use-dashboard-reports";
import { RuntimeLogTerminal } from "@/features/runtime-control/ui/runtime-log-terminal";
import { ReportsHubModal } from "@/features/runtime-control/ui/reports-hub-modal";
import { WorkReportModal } from "@/features/runtime-control/ui/work-report-modal";

type DashboardRuntimeOverlaysProps = {
  isLogTerminalOpen: boolean;
  isReportHubOpen: boolean;
  markReportWorkIdsAsSeen: (workdir: string, workIds: string[]) => void;
  normalizedWorkdir: string;
  onCloseLogTerminal: () => void;
  reportHubWorkdir: string;
  reportModalTask: DashboardReportModalTask | null;
  reportRefetchKey: number;
  reportWorkdirOptions: string[];
  setIsReportHubOpen: Dispatch<SetStateAction<boolean>>;
  setReportHubWorkdir: Dispatch<SetStateAction<string>>;
  setReportModalTask: Dispatch<SetStateAction<DashboardReportModalTask | null>>;
};

export function DashboardRuntimeOverlays({
  isLogTerminalOpen,
  isReportHubOpen,
  markReportWorkIdsAsSeen,
  normalizedWorkdir,
  onCloseLogTerminal,
  reportHubWorkdir,
  reportModalTask,
  reportRefetchKey,
  reportWorkdirOptions,
  setIsReportHubOpen,
  setReportHubWorkdir,
  setReportModalTask,
}: DashboardRuntimeOverlaysProps) {
  return (
    <>
      {isReportHubOpen && reportHubWorkdir && (
        <ReportsHubModal
          workdirs={reportWorkdirOptions}
          initialWorkdir={reportHubWorkdir}
          onClose={() => setIsReportHubOpen(false)}
          onWorkdirViewed={markReportWorkIdsAsSeen}
          onOpenReport={({ workdir: targetWorkdir, workId, title }) => {
            markReportWorkIdsAsSeen(targetWorkdir, [workId]);
            setIsReportHubOpen(false);
            setReportModalTask({
              workdir: targetWorkdir,
              workId,
              title,
            });
          }}
        />
      )}
      {reportModalTask && (
        <WorkReportModal
          workId={reportModalTask.workId}
          workdir={reportModalTask.workdir}
          taskTitle={reportModalTask.title}
          refetchKey={reportRefetchKey}
          onClose={() => {
            const targetWorkdir = reportModalTask.workdir;
            setReportModalTask(null);
            setReportHubWorkdir(targetWorkdir);
            setIsReportHubOpen(true);
          }}
        />
      )}
      {isLogTerminalOpen && normalizedWorkdir && (
        <RuntimeLogTerminal
          workdir={normalizedWorkdir}
          onClose={onCloseLogTerminal}
        />
      )}
    </>
  );
}
