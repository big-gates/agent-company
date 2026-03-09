import type {
  CycleReport,
  RuntimeSnapshot,
  WorkTask,
} from "@/features/runtime-control/model/runtime-types";
import { isCompletedTaskStatus } from "@/features/runtime-control/model/runtime-stage";

import { sortWorkTasksByLatest } from "@/app/composition/dashboard/runtime/dashboard-runtime-presentation";

export type DashboardCompoundFollowUpSuggestion = {
  summary: string;
  directiveDraft: string;
};

type ResolveCompoundFollowUpStatusTextParams = {
  autoFollowUpEnabled: boolean;
  autoFollowUpStopAfterCurrent: boolean;
  compoundFollowUpSuggestion: DashboardCompoundFollowUpSuggestion | null;
  currentStage: string | null;
  followUpTargetWorkId: string;
  hasChiefTarget: boolean;
  isCycleCompleted: boolean;
  isFetching: boolean;
};

interface ResolveFollowUpTargetWorkIdParams {
  activeWorkId: string;
  autoFollowUpEnabled: boolean;
  latestCompletedWorkId: string;
}

interface ResolveCompoundFollowUpQueryStateParams {
  autoFollowUpEnabled: boolean;
  currentStage: string | null;
  isCycleCompleted: boolean;
  normalizedWorkdir: string;
  followUpTargetWorkId: string;
}

interface ResolveAutoFollowUpControlStateParams {
  compoundFollowUpSuggestion: DashboardCompoundFollowUpSuggestion | null;
  hasChiefTarget: boolean;
  isSubmitDirectivePending: boolean;
  normalizedWorkdir: string;
}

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

export function resolveFollowUpTargetWorkId({
  activeWorkId,
  autoFollowUpEnabled,
  latestCompletedWorkId,
}: ResolveFollowUpTargetWorkIdParams) {
  return activeWorkId || (autoFollowUpEnabled ? latestCompletedWorkId : "");
}

export function resolveCompoundFollowUpQueryState({
  autoFollowUpEnabled,
  currentStage,
  isCycleCompleted,
  normalizedWorkdir,
  followUpTargetWorkId,
}: ResolveCompoundFollowUpQueryStateParams): {
  enabled: boolean;
  refetchInterval: false | number;
} {
  const shouldTrackCompoundStage =
    currentStage === "COMPOUND" && !isCycleCompleted;
  const enabled =
    !!normalizedWorkdir &&
    !!followUpTargetWorkId &&
    (autoFollowUpEnabled || shouldTrackCompoundStage);

  return {
    enabled,
    refetchInterval: autoFollowUpEnabled || shouldTrackCompoundStage ? 10_000 : false,
  };
}

export function resolveAutoFollowUpControlState({
  compoundFollowUpSuggestion,
  hasChiefTarget,
  isSubmitDirectivePending,
  normalizedWorkdir,
}: ResolveAutoFollowUpControlStateParams) {
  const canSubmitDirective =
    !!normalizedWorkdir && hasChiefTarget && !isSubmitDirectivePending;

  return {
    canApplyFollowUpDraft:
      !!compoundFollowUpSuggestion?.directiveDraft && canSubmitDirective,
    canEnableAutoFollowUp:
      !!normalizedWorkdir &&
      hasChiefTarget &&
      !isSubmitDirectivePending,
  };
}

export function resolveCompoundFollowUpStatusText({
  autoFollowUpEnabled,
  autoFollowUpStopAfterCurrent,
  compoundFollowUpSuggestion,
  currentStage,
  followUpTargetWorkId,
  hasChiefTarget,
  isCycleCompleted,
  isFetching,
}: ResolveCompoundFollowUpStatusTextParams): string {
  if (autoFollowUpEnabled && autoFollowUpStopAfterCurrent) {
    return "자동 연쇄 실행 OFF 예약: 현재 진행 중인 실행이 끝나면 중지합니다.";
  }
  if (autoFollowUpEnabled && !hasChiefTarget) {
    return "자동 연쇄 실행을 위해 orchestrator 에이전트를 먼저 생성해 주세요.";
  }
  if (!followUpTargetWorkId) {
    return autoFollowUpEnabled
      ? "자동 연쇄 실행 ON: 후속 제안을 확인할 작업을 기다리는 중입니다."
      : "활성 작업이 없어 후속 제안을 대기 중입니다.";
  }
  if (isFetching) {
    return "후속 제안을 분석하고 있습니다...";
  }
  if (!compoundFollowUpSuggestion) {
    if (autoFollowUpEnabled) {
      return `자동 연쇄 실행 ON: ${followUpTargetWorkId} 후속 제안을 기다리는 중입니다.`;
    }
    if (currentStage && currentStage !== "COMPOUND") {
      return `현재 ${currentStage} 단계입니다. COMPOUND 단계에서 후속 제안이 생성됩니다.`;
    }
    if (isCycleCompleted) {
      return "사이클이 종료되어 후속 제안이 없습니다.";
    }
    return "현재 자동 생성된 후속 제안이 없습니다.";
  }
  return compoundFollowUpSuggestion.summary;
}
