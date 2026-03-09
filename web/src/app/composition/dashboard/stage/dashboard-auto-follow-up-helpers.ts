import type {
  CycleReport,
  RuntimeSnapshot,
  WorkTask,
} from "@/features/runtime-control/model/runtime-types";
import { isCompletedTaskStatus } from "@/features/runtime-control/model/runtime-stage";

import { sortWorkTasksByLatest } from "@/app/composition/dashboard/runtime/dashboard-runtime-presentation";
import type { DashboardCompoundFollowUpSuggestion } from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-model";

export function findLatestCompletedWorkForFollowUp(
  runtimeSnapshot: RuntimeSnapshot | undefined,
): WorkTask | null {
  const tasks = sortWorkTasksByLatest(
    runtimeSnapshot?.tasks ?? [],
    runtimeSnapshot?.events ?? [],
  );
  return tasks.find((task) => isCompletedTaskStatus(task.status)) ?? null;
}

export function buildCompoundFollowUpSuggestion(
  report: CycleReport | undefined,
): DashboardCompoundFollowUpSuggestion | null {
  if (!report?.followUpSuggested) {
    return null;
  }

  const directiveDraft = report.followUpDirectiveDraft?.trim() || "";
  if (!directiveDraft) {
    return null;
  }

  return {
    summary:
      report.followUpSummary?.trim() ||
      "COMPOUND 단계에서 후속 실행 항목이 감지되었습니다.",
    directiveDraft,
  };
}
