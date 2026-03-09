import { useMemo, useRef, useState } from "react";

import {
  buildAutoFollowUpHintText,
} from "@/app/composition/dashboard/stage/dashboard-stage-presentation";
import type { DashboardRuntimeStageContext } from "@/app/composition/dashboard/runtime/dashboard-runtime-stage-context";
import { useDashboardAutoFollowUpDerivations } from "@/app/composition/dashboard/stage/use-dashboard-auto-follow-up-derivations";
import { useDashboardAutoFollowUpLifecycle } from "@/app/composition/dashboard/stage/use-dashboard-auto-follow-up-lifecycle";
import type { RuntimeSnapshot } from "@/features/runtime-control/model/runtime-types";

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
  const runtimeRefs = useMemo(
    () => ({
      autoFollowUpRetryAfterMsRef,
      autoFollowUpStopAfterCurrentRef,
      autoFollowUpSubmittedKeysRef,
      autoFollowUpSubmittingRef,
    }),
    [],
  );
  const {
    canApplyFollowUpDraft,
    canEnableAutoFollowUp,
    compoundFollowUpQueryIsFetching,
    compoundFollowUpStatusText,
    compoundFollowUpSuggestion,
    followUpTargetWorkId,
  } = useDashboardAutoFollowUpDerivations({
    autoFollowUpEnabled,
    autoFollowUpStopAfterCurrent: autoFollowUpStopAfterCurrentRef.current,
    hasChiefTarget,
    isSubmitDirectivePending,
    normalizedWorkdir,
    runtimeSnapshot,
    runtimeStageContext,
  });

  const autoFollowUpHintText = buildAutoFollowUpHintText(
    autoFollowUpEnabled,
    autoFollowUpStopAfterCurrentRef.current,
  );

  const { onToggleAutoFollowUp } = useDashboardAutoFollowUpLifecycle({
    autoFollowUpEnabled,
    runtimeRefs,
    compoundFollowUpQueryIsFetching,
    compoundFollowUpSuggestion,
    followUpTargetWorkId,
    hasChiefTarget,
    isSubmitDirectivePending,
    normalizedWorkdir,
    setAutoFollowUpEnabled,
    setDirectiveMessage,
    submitDirective,
  });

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
