export const APPROVAL_USER_ID_KEY = "agent-company.approval.user-id";
export const APPROVAL_USER_TOKEN_KEY = "agent-company.approval.user-token";
const AUTO_FOLLOW_UP_ENABLED_KEY_PREFIX = "agent-company.auto-follow-up.enabled.";
const REPORT_SEEN_WORK_IDS_KEY_PREFIX = "agent-company.report-seen.work-ids.";

export function readLocalStorageValue(key: string, fallback: string) {
  if (typeof window === "undefined") {
    return fallback;
  }

  const loaded = window.localStorage.getItem(key);
  if (!loaded) {
    return fallback;
  }

  const normalized = loaded.trim();
  return normalized || fallback;
}

export function saveLocalStorageValue(key: string, value: string) {
  if (typeof window === "undefined") {
    return;
  }

  const normalized = value.trim();
  if (!normalized) {
    window.localStorage.removeItem(key);
    return;
  }

  window.localStorage.setItem(key, normalized);
}

function buildAutoFollowUpEnabledStorageKey(workdir: string) {
  return `${AUTO_FOLLOW_UP_ENABLED_KEY_PREFIX}${workdir}`;
}

function buildReportSeenWorkIdsStorageKey(workdir: string) {
  return `${REPORT_SEEN_WORK_IDS_KEY_PREFIX}${workdir}`;
}

export function dedupeNonEmptyStrings(values: string[]) {
  return Array.from(
    new Set(
      values
        .map((value) => value.trim())
        .filter((value) => value.length > 0),
    ),
  );
}

export function splitSimpleDraftItems(raw: string, maxItems = 12) {
  const normalized = raw.trim();
  if (!normalized) {
    return [];
  }

  const tokens = normalized.includes("\n")
    ? normalized.split("\n")
    : normalized.split(/[,;]+/);
  return dedupeNonEmptyStrings(tokens).slice(0, maxItems);
}

export function joinSimpleDraftItems(values: string[]) {
  return dedupeNonEmptyStrings(values).join("\n");
}

export function readAutoFollowUpEnabled(workdir: string): boolean {
  const normalizedWorkdir = workdir.trim();
  if (!normalizedWorkdir) {
    return false;
  }

  return (
    readLocalStorageValue(
      buildAutoFollowUpEnabledStorageKey(normalizedWorkdir),
      "false",
    ) === "true"
  );
}

export function saveAutoFollowUpEnabled(workdir: string, enabled: boolean) {
  const normalizedWorkdir = workdir.trim();
  if (!normalizedWorkdir) {
    return;
  }

  saveLocalStorageValue(
    buildAutoFollowUpEnabledStorageKey(normalizedWorkdir),
    enabled ? "true" : "",
  );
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
