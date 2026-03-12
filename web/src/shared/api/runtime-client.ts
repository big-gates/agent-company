const DEFAULT_BASE_URL = "http://127.0.0.1:4070";

function resolveBaseUrl(value: string | undefined, fallback: string) {
  if (!value) {
    return fallback;
  }

  const normalized = value.trim();
  if (!normalized) {
    return fallback;
  }

  return normalized.replace(/\/+$/, "");
}

function normalizeMessage(value: string) {
  return value.replace(/\s+/g, " ").trim();
}

function previewMessage(value: string, maxLength = 180) {
  const normalized = normalizeMessage(value);
  if (!normalized) {
    return "";
  }

  if (normalized.length <= maxLength) {
    return normalized;
  }

  return `${normalized.slice(0, maxLength - 1)}…`;
}

function extractRuntimeErrorMessage(payload: unknown) {
  if (typeof payload === "string") {
    return previewMessage(payload);
  }

  if (!payload || typeof payload !== "object") {
    return "";
  }

  const candidates = ["error", "message", "detail", "errorMessage"] as const;

  for (const key of candidates) {
    const value = (payload as Record<string, unknown>)[key];
    if (typeof value === "string" && value.trim()) {
      return previewMessage(value);
    }
  }

  return "";
}

const RUNTIME_API_BASE_URL = resolveBaseUrl(
  import.meta.env.VITE_RUNTIME_API_BASE_URL,
  DEFAULT_BASE_URL,
);
const RUNTIME_WS_URL_FROM_ENV = resolveBaseUrl(
  import.meta.env.VITE_RUNTIME_WS_URL,
  "",
);

async function requestRuntime(
  path: string,
  init?: RequestInit,
): Promise<{
  response: Response;
  payload: unknown;
  rawText: string;
}> {
  const endpoint = `${RUNTIME_API_BASE_URL}${path}`;
  let response: Response;
  const headers = new Headers(init?.headers);

  if (!headers.has("Content-Type")) {
    headers.set("Content-Type", "application/json");
  }

  const { headers: _ignored, ...restInit } = init ?? {};

  try {
    response = await fetch(endpoint, {
      ...restInit,
      headers,
    });
  } catch (error) {
    const reason =
      error instanceof Error && error.message.trim()
        ? previewMessage(error.message)
        : "알 수 없는 네트워크 오류";
    throw new Error(`API 서버 연결 실패 (${path}, base=${RUNTIME_API_BASE_URL}): ${reason}`);
  }

  const rawText = await response.text().catch(() => "");
  let payload: unknown = null;
  if (rawText.trim()) {
    try {
      payload = JSON.parse(rawText) as unknown;
    } catch {
      payload = rawText;
    }
  }

  if (!response.ok) {
    const message =
      extractRuntimeErrorMessage(payload) ||
      `${response.status} ${response.statusText || "HTTP_ERROR"}`;
    throw new Error(
      `런타임 API 호출 실패 (${response.status}, ${path}, base=${RUNTIME_API_BASE_URL}): ${message}`,
    );
  }

  return {
    response,
    payload,
    rawText,
  };
}

export async function requestRuntimeJson<T>(
  path: string,
  init?: RequestInit,
): Promise<T> {
  const { payload } = await requestRuntime(path, init);
  return payload as T;
}

export async function requestRuntimeVoid(
  path: string,
  init?: RequestInit,
): Promise<void> {
  await requestRuntime(path, init);
}

export async function requestRuntimeText(
  path: string,
  init?: RequestInit,
): Promise<string> {
  const { payload, rawText } = await requestRuntime(path, init);
  if (typeof payload === "string") {
    return payload;
  }

  return rawText;
}

export function requireWorkdir(workdir: string) {
  const normalized = workdir.trim();
  if (!normalized) {
    throw new Error("워킹 디렉토리를 먼저 선택해 주세요.");
  }

  return normalized;
}

export function getRuntimeWebSocketUrl() {
  if (RUNTIME_WS_URL_FROM_ENV.trim()) {
    return RUNTIME_WS_URL_FROM_ENV;
  }

  const base = new URL(RUNTIME_API_BASE_URL);
  const protocol = base.protocol === "https:" ? "wss:" : "ws:";
  return `${protocol}//${base.host}/ws/runtime`;
}
