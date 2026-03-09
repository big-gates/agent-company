import {
  readLocalStorageValue,
  saveLocalStorageValue,
} from "@/app/composition/dashboard/runtime/dashboard-local-storage-helpers";
import { dedupeNonEmptyStrings } from "@/app/composition/dashboard/runtime/dashboard-storage-list-helpers";

const REPORT_SEEN_WORK_IDS_KEY_PREFIX = "agent-company.report-seen.work-ids.";

function buildReportSeenWorkIdsStorageKey(workdir: string) {
  return `${REPORT_SEEN_WORK_IDS_KEY_PREFIX}${workdir}`;
}

export function readSeenReportWorkIds(workdir: string): string[] {
  const normalizedWorkdir = workdir.trim();
  if (!normalizedWorkdir) {
    return [];
  }

  const raw = readLocalStorageValue(
    buildReportSeenWorkIdsStorageKey(normalizedWorkdir),
    "",
  );
  if (!raw) {
    return [];
  }

  try {
    const parsed = JSON.parse(raw) as unknown;
    if (!Array.isArray(parsed)) {
      return [];
    }

    return dedupeNonEmptyStrings(
      parsed.filter((item): item is string => typeof item === "string"),
    );
  } catch {
    return [];
  }
}

export function saveSeenReportWorkIds(workdir: string, workIds: string[]) {
  const normalizedWorkdir = workdir.trim();
  if (!normalizedWorkdir) {
    return;
  }

  const deduped = dedupeNonEmptyStrings(workIds);
  if (deduped.length === 0) {
    saveLocalStorageValue(buildReportSeenWorkIdsStorageKey(normalizedWorkdir), "");
    return;
  }

  saveLocalStorageValue(
    buildReportSeenWorkIdsStorageKey(normalizedWorkdir),
    JSON.stringify(deduped),
  );
}
