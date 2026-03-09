import type { QueryClient } from "@tanstack/react-query";

import type { RuntimeSnapshot } from "@/features/runtime-control/model/runtime-types";
import { queryKeys } from "@/shared/api/query-keys";

export function syncDashboardRuntimeTaskSnapshot({
  normalizedWorkdir,
  queryClient,
  snapshot,
}: {
  normalizedWorkdir: string;
  queryClient: QueryClient;
  snapshot: RuntimeSnapshot;
}) {
  queryClient.setQueryData(
    queryKeys.runtime.status(normalizedWorkdir || "none"),
    snapshot,
  );
}

export function buildDashboardTaskControlErrorMessage({
  actionLabel,
  error,
  fallback,
  toUiErrorMessage,
}: {
  actionLabel: string;
  error: unknown;
  fallback: string;
  toUiErrorMessage: (error: unknown, fallback: string) => string;
}) {
  return `${actionLabel}: ${toUiErrorMessage(error, fallback)}`;
}
