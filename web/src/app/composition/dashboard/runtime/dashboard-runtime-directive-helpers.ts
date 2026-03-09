export function toDirectiveDueBy(hours: number) {
  return new Date(Date.now() + hours * 60 * 60 * 1000).toISOString();
}

export function toUiErrorMessage(error: unknown, fallback: string) {
  if (error instanceof Error && error.message.trim()) {
    return error.message;
  }

  return fallback;
}

export function isAutoFollowUpNonRetryableError(message: string) {
  const normalized = message.toLowerCase();
  return (
    normalized.includes("런타임 api 호출 실패 (400,") ||
    normalized.includes("런타임 api 호출 실패 (401,") ||
    normalized.includes("런타임 api 호출 실패 (403,") ||
    normalized.includes("런타임 api 호출 실패 (404,") ||
    normalized.includes("런타임 api 호출 실패 (409,") ||
    normalized.includes("검증 실패:")
  );
}
