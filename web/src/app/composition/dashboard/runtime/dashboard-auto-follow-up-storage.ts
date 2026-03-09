import {
  readLocalStorageValue,
  saveLocalStorageValue,
} from "@/app/composition/dashboard/runtime/dashboard-local-storage-helpers";

const AUTO_FOLLOW_UP_ENABLED_KEY_PREFIX = "agent-company.auto-follow-up.enabled.";

function buildAutoFollowUpEnabledStorageKey(workdir: string) {
  return `${AUTO_FOLLOW_UP_ENABLED_KEY_PREFIX}${workdir}`;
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
