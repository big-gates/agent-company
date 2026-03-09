import { useState } from "react";
import type { QueryClient } from "@tanstack/react-query";

import { useDashboardApprovalAccountState } from "@/app/composition/dashboard/advanced-controls/use-dashboard-approval-account-state";
import type { RuntimeOrgChartResponse } from "@/features/runtime-control/model/runtime-types";
import { useDashboardApprovalEventMutation } from "./use-dashboard-approval-event-mutation";

type UseDashboardApprovalFlowParams = {
  normalizedWorkdir: string;
  orgChart: RuntimeOrgChartResponse | undefined;
  queryClient: QueryClient;
  selectedGroupId: string;
  setDirectiveMessage: (message: string) => void;
  toUiErrorMessage: (error: unknown, fallback: string) => string;
};

export function useDashboardApprovalFlow({
  normalizedWorkdir,
  orgChart,
  queryClient,
  selectedGroupId,
  setDirectiveMessage,
  toUiErrorMessage,
}: UseDashboardApprovalFlowParams) {
  const approvalAccountState = useDashboardApprovalAccountState();
  const [activeApprovalItemId, setActiveApprovalItemId] = useState("");

  const createApprovalEventMutation = useDashboardApprovalEventMutation({
    approvalActor: approvalAccountState.approvalActor,
    approvalToken: approvalAccountState.approvalToken,
    normalizedWorkdir,
    orgChart,
    queryClient,
    selectedGroupId,
    setActiveApprovalItemId,
    setDirectiveMessage,
    toUiErrorMessage,
  });

  return {
    activeApprovalItemId,
    approvalActor: approvalAccountState.approvalActor,
    approvalToken: approvalAccountState.approvalToken,
    createApprovalEventMutation,
    setApprovalActor: approvalAccountState.setApprovalActor,
    setApprovalToken: approvalAccountState.setApprovalToken,
  };
}
