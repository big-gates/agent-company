export function sanitizeFriendlyActivityMemo(raw: string) {
  return raw
    .replace(/\[(stdout|stderr|system|agent-company|rag-reindex)[^\]]*\]/gi, " ")
    .replace(
      /\b(?:requestId|workId|pid|durationMs|timeoutMs|startedAt|endedAt|label|outputDir|provider|stage|agent|status|detail|enforceWorkChange)=[^\s,)]+/g,
      " ",
    )
    .replace(/[`"'\\|<>]/g, " ")
    .replace(/\s+/g, " ")
    .trim();
}

export function isTechnicalActivityMemo(cleanedMessage: string) {
  return (
    cleanedMessage.includes("/") ||
    cleanedMessage.includes("--") ||
    /\.(ts|tsx|js|jsx|rs|md|json|yaml|yml|toml)\b/i.test(cleanedMessage) ||
    /\b(uv|npm|pnpm|cargo|python|node|pid|requestid|timeoutms|durationms)\b/i.test(
      cleanedMessage,
    )
  );
}
