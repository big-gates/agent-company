export {
  APPROVAL_USER_ID_KEY,
  APPROVAL_USER_TOKEN_KEY,
  readLocalStorageValue,
  saveLocalStorageValue,
} from "@/app/composition/dashboard/runtime/dashboard-local-storage-helpers";
export {
  readAutoFollowUpEnabled,
  saveAutoFollowUpEnabled,
} from "@/app/composition/dashboard/runtime/dashboard-auto-follow-up-storage";
export {
  readSeenReportWorkIds,
  saveSeenReportWorkIds,
} from "@/app/composition/dashboard/runtime/dashboard-report-storage-helpers";
export {
  dedupeNonEmptyStrings,
  joinSimpleDraftItems,
  splitSimpleDraftItems,
} from "@/app/composition/dashboard/runtime/dashboard-storage-list-helpers";
