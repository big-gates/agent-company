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
