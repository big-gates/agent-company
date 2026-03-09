import { useEffect, useState } from "react";
import type { QueryClient } from "@tanstack/react-query";

import {
  APPROVAL_USER_ID_KEY,
  APPROVAL_USER_TOKEN_KEY,
  readLocalStorageValue,
  saveLocalStorageValue,
} from "@/app/composition/dashboard/dashboard-storage";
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
  const [approvalActor, setApprovalActor] = useState(() =>
    readLocalStorageValue(APPROVAL_USER_ID_KEY, "ceo-user"),
  );
  const [approvalToken, setApprovalToken] = useState(() =>
    readLocalStorageValue(APPROVAL_USER_TOKEN_KEY, ""),
  );
  const [activeApprovalItemId, setActiveApprovalItemId] = useState("");

  useEffect(() => {
    saveLocalStorageValue(APPROVAL_USER_ID_KEY, approvalActor);
  }, [approvalActor]);

  useEffect(() => {
    saveLocalStorageValue(APPROVAL_USER_TOKEN_KEY, approvalToken);
  }, [approvalToken]);

  const createApprovalEventMutation = useDashboardApprovalEventMutation({
    approvalActor,
    approvalToken,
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
    approvalActor,
    approvalToken,
    createApprovalEventMutation,
    setApprovalActor,
    setApprovalToken,
  };
}
