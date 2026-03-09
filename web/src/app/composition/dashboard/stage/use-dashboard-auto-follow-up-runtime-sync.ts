import { useEffect } from "react";

import type { DashboardAutoFollowUpLifecycleRuntimeParams } from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-lifecycle-model";
import { resetAutoFollowUpRuntimeState } from "@/app/composition/dashboard/stage/dashboard-auto-follow-up-lifecycle-helpers";
import {
  readAutoFollowUpEnabled,
} from "@/app/composition/dashboard/runtime/dashboard-storage";

export function useDashboardAutoFollowUpRuntimeSync({
  followUpTargetWorkId,
  normalizedWorkdir,
  runtimeRefs,
  setAutoFollowUpEnabled,
}: DashboardAutoFollowUpLifecycleRuntimeParams) {
  useEffect(() => {
    setAutoFollowUpEnabled(readAutoFollowUpEnabled(normalizedWorkdir));
    resetAutoFollowUpRuntimeState(runtimeRefs);
  }, [normalizedWorkdir, runtimeRefs, setAutoFollowUpEnabled]);

  useEffect(() => {
    resetAutoFollowUpRuntimeState(runtimeRefs);
  }, [followUpTargetWorkId, runtimeRefs]);
}
