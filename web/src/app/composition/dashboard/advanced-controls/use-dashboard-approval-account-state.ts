import { useEffect, useState } from "react";

import {
  APPROVAL_USER_ID_KEY,
  APPROVAL_USER_TOKEN_KEY,
  readLocalStorageValue,
  saveLocalStorageValue,
} from "@/app/composition/dashboard/runtime/dashboard-storage";

export function useDashboardApprovalAccountState() {
  const [approvalActor, setApprovalActor] = useState(() =>
    readLocalStorageValue(APPROVAL_USER_ID_KEY, "ceo-user"),
  );
  const [approvalToken, setApprovalToken] = useState(() =>
    readLocalStorageValue(APPROVAL_USER_TOKEN_KEY, ""),
  );

  useEffect(() => {
    saveLocalStorageValue(APPROVAL_USER_ID_KEY, approvalActor);
  }, [approvalActor]);

  useEffect(() => {
    saveLocalStorageValue(APPROVAL_USER_TOKEN_KEY, approvalToken);
  }, [approvalToken]);

  return {
    approvalActor,
    approvalToken,
    setApprovalActor,
    setApprovalToken,
  };
}
