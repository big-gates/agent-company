import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useQuery } from "@tanstack/react-query";

import {
  buildAutoFollowUpHintText,
} from "@/app/composition/dashboard/dashboard-stage-presentation";
import {
  isAutoFollowUpNonRetryableError,
  sortWorkTasksByLatest,
  toUiErrorMessage,
} from "@/app/composition/dashboard/dashboard-runtime-presentation";
import type { DashboardRuntimeStageContext } from "@/app/composition/dashboard/dashboard-runtime-stage-context";
import {
  readAutoFollowUpEnabled,
  saveAutoFollowUpEnabled,
} from "@/app/composition/dashboard/dashboard-storage";
import { getCycleReport } from "@/features/runtime-control/api/runtime-api";
import type { RuntimeSnapshot } from "@/features/runtime-control/model/runtime-types";
import { isCompletedTaskStatus } from "@/features/runtime-control/model/runtime-stage";

export type DashboardCompoundFollowUpSuggestion = {
  summary: string;
  directiveDraft: string;
};

type UseDashboardAutoFollowUpParams = {
  normalizedWorkdir: string;
  hasChiefTarget: boolean;
  runtimeSnapshot: RuntimeSnapshot | undefined;
  runtimeStageContext: Pick<
    DashboardRuntimeStageContext,
    "activeWorkId" | "currentStage" | "isCycleCompleted"
  >;
  isSubmitDirectivePending: boolean;
  submitDirective: (instruction: string) => Promise<{ directiveId: string }>;
  setDirectiveMessage: (message: string) => void;
};

export function useDashboardAutoFollowUp({
  normalizedWorkdir,
  hasChiefTarget,
  runtimeSnapshot,
  runtimeStageContext,
  isSubmitDirectivePending,
  submitDirective,
  setDirectiveMessage,
}: UseDashboardAutoFollowUpParams) {
  const [autoFollowUpEnabled, setAutoFollowUpEnabled] = useState(false);
  const autoFollowUpSubmittedKeysRef = useRef<Set<string>>(new Set());
  const autoFollowUpSubmittingRef = useRef(false);
  const autoFollowUpRetryAfterMsRef = useRef(0);
  const autoFollowUpStopAfterCurrentRef = useRef(false);

  const latestCompletedWorkForFollowUp = useMemo(() => {
    const tasks = sortWorkTasksByLatest(
      runtimeSnapshot?.tasks ?? [],
      runtimeSnapshot?.events ?? [],
    );
    return tasks.find((task) => isCompletedTaskStatus(task.status)) ?? null;
  }, [runtimeSnapshot?.events, runtimeSnapshot?.tasks]);

  const followUpTargetWorkId =
    runtimeStageContext.activeWorkId ||
    (autoFollowUpEnabled ? latestCompletedWorkForFollowUp?.workId ?? "" : "");

  const compoundFollowUpQuery = useQuery({
    queryKey: [
      "runtime",
      "cycle-report-follow-up",
      normalizedWorkdir || "none",
      followUpTargetWorkId || "none",
    ],
    queryFn: () => getCycleReport(normalizedWorkdir, followUpTargetWorkId),
    enabled:
      !!normalizedWorkdir &&
      !!followUpTargetWorkId &&
      (autoFollowUpEnabled ||
        (runtimeStageContext.currentStage === "COMPOUND" &&
          !runtimeStageContext.isCycleCompleted)),
    staleTime: 5_000,
    refetchInterval:
      autoFollowUpEnabled ||
      (runtimeStageContext.currentStage === "COMPOUND" &&
        !runtimeStageContext.isCycleCompleted)
        ? 10_000
        : false,
  });

  const compoundFollowUpSuggestion = useMemo<DashboardCompoundFollowUpSuggestion | null>(() => {
    const report = compoundFollowUpQuery.data;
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
  }, [compoundFollowUpQuery.data]);

  const canSubmitDirective =
    !!normalizedWorkdir && hasChiefTarget && !isSubmitDirectivePending;
  const canApplyFollowUpDraft =
    !!compoundFollowUpSuggestion?.directiveDraft && canSubmitDirective;
  const canEnableAutoFollowUp =
    !!normalizedWorkdir &&
    hasChiefTarget &&
    !isSubmitDirectivePending;

  const compoundFollowUpStatusText = useMemo(() => {
    if (autoFollowUpEnabled && autoFollowUpStopAfterCurrentRef.current) {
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
    if (compoundFollowUpQuery.isFetching) {
      return "후속 제안을 분석하고 있습니다...";
    }
    if (!compoundFollowUpSuggestion) {
      if (autoFollowUpEnabled) {
        return `자동 연쇄 실행 ON: ${followUpTargetWorkId} 후속 제안을 기다리는 중입니다.`;
      }
      if (runtimeStageContext.currentStage && runtimeStageContext.currentStage !== "COMPOUND") {
        return `현재 ${runtimeStageContext.currentStage} 단계입니다. COMPOUND 단계에서 후속 제안이 생성됩니다.`;
      }
      if (runtimeStageContext.isCycleCompleted) {
        return "사이클이 종료되어 후속 제안이 없습니다.";
      }
      return "현재 자동 생성된 후속 제안이 없습니다.";
    }
    return compoundFollowUpSuggestion.summary;
  }, [
    autoFollowUpEnabled,
    compoundFollowUpQuery.isFetching,
    compoundFollowUpSuggestion,
    followUpTargetWorkId,
    hasChiefTarget,
    runtimeStageContext.currentStage,
    runtimeStageContext.isCycleCompleted,
  ]);

  const autoFollowUpHintText = buildAutoFollowUpHintText(
    autoFollowUpEnabled,
    autoFollowUpStopAfterCurrentRef.current,
  );

  const setAutoFollowUpEnabledForCurrentWorkdir = useCallback(
    (enabled: boolean) => {
      setAutoFollowUpEnabled(enabled);
      saveAutoFollowUpEnabled(normalizedWorkdir, enabled);
    },
    [normalizedWorkdir],
  );

  useEffect(() => {
    setAutoFollowUpEnabled(readAutoFollowUpEnabled(normalizedWorkdir));
    autoFollowUpSubmittedKeysRef.current.clear();
    autoFollowUpSubmittingRef.current = false;
    autoFollowUpRetryAfterMsRef.current = 0;
    autoFollowUpStopAfterCurrentRef.current = false;
  }, [normalizedWorkdir]);

  useEffect(() => {
    autoFollowUpSubmittedKeysRef.current.clear();
    autoFollowUpSubmittingRef.current = false;
    autoFollowUpRetryAfterMsRef.current = 0;
    autoFollowUpStopAfterCurrentRef.current = false;
  }, [followUpTargetWorkId]);

  useEffect(() => {
    if (!autoFollowUpEnabled) {
      return;
    }
    if (!normalizedWorkdir) {
      setAutoFollowUpEnabled(false);
      return;
    }
    if (autoFollowUpStopAfterCurrentRef.current) {
      if (!isSubmitDirectivePending && !autoFollowUpSubmittingRef.current) {
        autoFollowUpStopAfterCurrentRef.current = false;
        autoFollowUpRetryAfterMsRef.current = 0;
        setAutoFollowUpEnabledForCurrentWorkdir(false);
        setDirectiveMessage("현재 진행 중인 후속 실행 완료 후 자동 연쇄 실행을 중지했습니다.");
      }
      return;
    }
    if (!hasChiefTarget) {
      return;
    }
    if (compoundFollowUpQuery.isFetching || !followUpTargetWorkId) {
      return;
    }
    if (!compoundFollowUpSuggestion) {
      return;
    }
    if (isSubmitDirectivePending || autoFollowUpSubmittingRef.current) {
      return;
    }
    if (Date.now() < autoFollowUpRetryAfterMsRef.current) {
      return;
    }

    const submissionKey = [
      followUpTargetWorkId,
      compoundFollowUpSuggestion.directiveDraft,
    ].join("::");
    if (autoFollowUpSubmittedKeysRef.current.has(submissionKey)) {
      return;
    }

    autoFollowUpSubmittedKeysRef.current.add(submissionKey);
    autoFollowUpSubmittingRef.current = true;
    const activeWorkId = followUpTargetWorkId;
    void submitDirective(compoundFollowUpSuggestion.directiveDraft)
      .then((response) => {
        autoFollowUpRetryAfterMsRef.current = 0;
        setDirectiveMessage(
          `[자동 후속] ${activeWorkId} 후속 directive 등록 완료: ${response.directiveId}`,
        );
      })
      .catch((error) => {
        autoFollowUpSubmittedKeysRef.current.delete(submissionKey);
        const errorMessage = toUiErrorMessage(error, "directive 실행 오류");
        if (isAutoFollowUpNonRetryableError(errorMessage)) {
          autoFollowUpRetryAfterMsRef.current = 0;
          autoFollowUpStopAfterCurrentRef.current = false;
          setAutoFollowUpEnabledForCurrentWorkdir(false);
          setDirectiveMessage(
            `[자동 후속] 실행 실패: ${errorMessage} (비재시도 오류로 자동 연쇄 실행을 중지했습니다.)`,
          );
          return;
        }

        autoFollowUpRetryAfterMsRef.current = Date.now() + 10_000;
        setDirectiveMessage(`[자동 후속] 실행 실패: ${errorMessage} (10초 후 재시도)`);
      })
      .finally(() => {
        autoFollowUpSubmittingRef.current = false;
      });
  }, [
    autoFollowUpEnabled,
    normalizedWorkdir,
    hasChiefTarget,
    followUpTargetWorkId,
    compoundFollowUpSuggestion,
    compoundFollowUpQuery.isFetching,
    setAutoFollowUpEnabledForCurrentWorkdir,
    isSubmitDirectivePending,
    submitDirective,
    setDirectiveMessage,
  ]);

  const onToggleAutoFollowUp = useCallback(() => {
    if (autoFollowUpEnabled) {
      if (isSubmitDirectivePending || autoFollowUpSubmittingRef.current) {
        autoFollowUpStopAfterCurrentRef.current = true;
        setDirectiveMessage("현재 진행 중인 후속 실행이 끝나면 자동 연쇄 실행을 중지합니다.");
        return;
      }

      autoFollowUpStopAfterCurrentRef.current = false;
      autoFollowUpRetryAfterMsRef.current = 0;
      setAutoFollowUpEnabledForCurrentWorkdir(false);
      setDirectiveMessage("후속 자동 연쇄 실행을 중지했습니다.");
      return;
    }

    if (!hasChiefTarget) {
      setDirectiveMessage("자동 후속 실행 전 orchestrator 에이전트를 최소 1명 생성해 주세요.");
      return;
    }

    autoFollowUpSubmittedKeysRef.current.clear();
    autoFollowUpStopAfterCurrentRef.current = false;
    autoFollowUpRetryAfterMsRef.current = 0;
    setAutoFollowUpEnabledForCurrentWorkdir(true);
    setDirectiveMessage("자동 연쇄 실행을 ON으로 전환했습니다. 후속 제안이 나오면 계속 자동 실행합니다.");
  }, [
    autoFollowUpEnabled,
    hasChiefTarget,
    isSubmitDirectivePending,
    setAutoFollowUpEnabledForCurrentWorkdir,
    setDirectiveMessage,
  ]);

  return {
    autoFollowUpEnabled,
    autoFollowUpHintText,
    autoFollowUpStopAfterCurrent: autoFollowUpStopAfterCurrentRef.current,
    canApplyFollowUpDraft,
    canEnableAutoFollowUp,
    compoundFollowUpStatusText,
    compoundFollowUpSuggestion,
    onToggleAutoFollowUp,
  };
}
