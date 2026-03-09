import { useCallback } from "react";

import type { DashboardAutoFollowUpLifecycleControlParams } from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-lifecycle-model";
import {
  enableAutoFollowUp,
  stopAutoFollowUp,
} from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-lifecycle-helpers";

export function useDashboardAutoFollowUpToggle({
  autoFollowUpEnabled,
  hasChiefTarget,
  isSubmitDirectivePending,
  runtimeRefs,
  setAutoFollowUpEnabledForCurrentWorkdir,
  setDirectiveMessage,
}: Pick<
  DashboardAutoFollowUpLifecycleControlParams,
  | "autoFollowUpEnabled"
  | "hasChiefTarget"
  | "isSubmitDirectivePending"
  | "runtimeRefs"
  | "setAutoFollowUpEnabledForCurrentWorkdir"
  | "setDirectiveMessage"
>) {
  return useCallback(() => {
    if (autoFollowUpEnabled) {
      if (isSubmitDirectivePending || runtimeRefs.autoFollowUpSubmittingRef.current) {
        runtimeRefs.autoFollowUpStopAfterCurrentRef.current = true;
        setDirectiveMessage("현재 진행 중인 후속 실행이 끝나면 자동 연쇄 실행을 중지합니다.");
        return;
      }

      stopAutoFollowUp({
        autoFollowUpRetryAfterMsRef: runtimeRefs.autoFollowUpRetryAfterMsRef,
        autoFollowUpStopAfterCurrentRef: runtimeRefs.autoFollowUpStopAfterCurrentRef,
        message: "후속 자동 연쇄 실행을 중지했습니다.",
        setAutoFollowUpEnabledForCurrentWorkdir,
        setDirectiveMessage,
      });
      return;
    }

    if (!hasChiefTarget) {
      setDirectiveMessage("자동 후속 실행 전 orchestrator 에이전트를 최소 1명 생성해 주세요.");
      return;
    }

    enableAutoFollowUp({
      autoFollowUpRetryAfterMsRef: runtimeRefs.autoFollowUpRetryAfterMsRef,
      autoFollowUpStopAfterCurrentRef: runtimeRefs.autoFollowUpStopAfterCurrentRef,
      autoFollowUpSubmittedKeysRef: runtimeRefs.autoFollowUpSubmittedKeysRef,
      setAutoFollowUpEnabledForCurrentWorkdir,
      setDirectiveMessage,
    });
  }, [
    autoFollowUpEnabled,
    hasChiefTarget,
    isSubmitDirectivePending,
    runtimeRefs,
    setAutoFollowUpEnabledForCurrentWorkdir,
    setDirectiveMessage,
  ]);
}
