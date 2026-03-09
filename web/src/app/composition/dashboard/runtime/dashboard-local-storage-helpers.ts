export const APPROVAL_USER_ID_KEY = "agent-company.approval.user-id";
export const APPROVAL_USER_TOKEN_KEY = "agent-company.approval.user-token";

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
