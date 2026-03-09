import { useMutation, type QueryClient } from "@tanstack/react-query";

import { toDirectiveDueBy } from "@/app/composition/dashboard/runtime/dashboard-runtime-presentation";
import { submitRuntimeDirective } from "@/features/runtime-control/api/runtime-api";
import type {
  RuntimeDirectiveResponse,
  RuntimeOperatingMode,
} from "@/features/runtime-control/model/runtime-types";
import { queryKeys } from "@/shared/api/query-keys";

const DEFAULT_DIRECTIVE_PRIORITY = "medium" as const;
const DEFAULT_DIRECTIVE_RISK_LEVEL = "unknown" as const;

type UseDashboardDirectiveMutationsParams = {
  directiveOperatingMode: RuntimeOperatingMode;
  normalizedWorkdir: string;
  queryClient: QueryClient;
  selectedGroupId: string;
  setDirectiveComplexityWarning: (warning: string | null) => void;
  setDirectiveInstruction: (instruction: string) => void;
  setDirectiveMessage: (message: string) => void;
  toUiErrorMessage: (error: unknown, fallback: string) => string;
};

export function useDashboardDirectiveMutations({
  directiveOperatingMode,
  normalizedWorkdir,
  queryClient,
  selectedGroupId,
  setDirectiveComplexityWarning,
  setDirectiveInstruction,
  setDirectiveMessage,
  toUiErrorMessage,
}: UseDashboardDirectiveMutationsParams) {
  const submitDirectiveMutation = useMutation({
    mutationFn: (instruction: string) =>
      submitRuntimeDirective({
        workdir: normalizedWorkdir,
        instruction,
        priority: DEFAULT_DIRECTIVE_PRIORITY,
        operatingMode: directiveOperatingMode,
        riskLevel: DEFAULT_DIRECTIVE_RISK_LEVEL,
        // backend가 지시문 의미를 기반으로 orchestrator를 자동 라우팅하도록 기본값을 사용한다.
        dueBy: toDirectiveDueBy(24),
      }),
    onSuccess: (response: RuntimeDirectiveResponse) => {
      setDirectiveInstruction("");
      setDirectiveMessage(`Directive 등록 완료: ${response.directiveId}`);
      setDirectiveComplexityWarning(response.complexityWarning ?? null);
      void queryClient.invalidateQueries({
        queryKey: queryKeys.runtime.status(normalizedWorkdir),
      });
      void queryClient.invalidateQueries({
        queryKey: queryKeys.runtime.scalingStatus(normalizedWorkdir, selectedGroupId || "none"),
      });
    },
    onError: (error) => {
      setDirectiveComplexityWarning(null);
      setDirectiveMessage(
        `Directive 실행 실패: ${toUiErrorMessage(error, "directive 실행 중 오류가 발생했습니다.")}`,
      );
    },
  });

  return {
    submitDirectiveMutation,
  };
}
