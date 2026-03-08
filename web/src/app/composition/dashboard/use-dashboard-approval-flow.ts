import { useEffect, useState } from "react";
import { useMutation, type QueryClient } from "@tanstack/react-query";

import {
  APPROVAL_USER_ID_KEY,
  APPROVAL_USER_TOKEN_KEY,
  readLocalStorageValue,
  saveLocalStorageValue,
} from "@/app/composition/dashboard/dashboard-storage";
import { resolveInboxTransition, type StageInboxItem } from "@/app/composition/dashboard/dashboard-stage-workflow";
import {
  recordRuntimeUserApproval,
  validateRuntimeApproval,
} from "@/features/runtime-control/api/runtime-api";
import type { RuntimeOrgChartResponse } from "@/features/runtime-control/model/runtime-types";
import { queryKeys } from "@/shared/api/query-keys";

type UseDashboardApprovalFlowParams = {
  normalizedWorkdir: string;
  orgChart: RuntimeOrgChartResponse | undefined;
  queryClient: QueryClient;
  selectedGroupId: string;
  setDirectiveMessage: (message: string) => void;
  toUiErrorMessage: (error: unknown, fallback: string) => string;
};

export function useDashboardApprovalFlow({
  normalizedWorkdir,
  orgChart,
  queryClient,
  selectedGroupId,
  setDirectiveMessage,
  toUiErrorMessage,
}: UseDashboardApprovalFlowParams) {
  const [approvalActor, setApprovalActor] = useState(() =>
    readLocalStorageValue(APPROVAL_USER_ID_KEY, "ceo-user"),
  );
  const [approvalToken, setApprovalToken] = useState(() =>
    readLocalStorageValue(APPROVAL_USER_TOKEN_KEY, ""),
  );
  const [activeApprovalItemId, setActiveApprovalItemId] = useState("");

  useEffect(() => {
    saveLocalStorageValue(APPROVAL_USER_ID_KEY, approvalActor);
  }, [approvalActor]);

  useEffect(() => {
    saveLocalStorageValue(APPROVAL_USER_TOKEN_KEY, approvalToken);
  }, [approvalToken]);

  const createApprovalEventMutation = useMutation({
    mutationFn: async (item: StageInboxItem) => {
      if (!normalizedWorkdir) {
        throw new Error("workdir를 먼저 선택해 주세요.");
      }
      if (!orgChart) {
        throw new Error("조직도 데이터를 불러온 뒤 다시 시도해 주세요.");
      }

      const transition = resolveInboxTransition(item);
      if (!transition) {
        throw new Error("승인 이벤트를 만들 전환 정보를 찾지 못했습니다.");
      }

      const rule = orgChart.approvalRules.find(
        (approvalRule) => approvalRule.transitionKey === transition.transitionKey,
      );
      const requiredLevels: Array<"orchestrator" | "worker"> =
        rule?.requiredOrgLevels.length
          ? [...rule.requiredOrgLevels]
          : ["orchestrator"];

      const candidates = orgChart.nodes.filter(
        (node) =>
          node.approvableTransitions.includes(transition.transitionKey) &&
          requiredLevels.includes(node.orgLevel),
      );
      const scopedCandidates =
        selectedGroupId
          ? candidates.filter((node) => node.groupId === selectedGroupId)
          : candidates;
      const approver = scopedCandidates[0] ?? candidates[0];
      if (!approver) {
        throw new Error(
          `승인 가능한 에이전트를 찾을 수 없습니다 (${transition.transitionKey}).`,
        );
      }

      const validateResult = await validateRuntimeApproval({
        workdir: normalizedWorkdir,
        workId: item.workId,
        fromStage: transition.fromStage,
        toStage: transition.toStage,
        approverAgentId: approver.agentId,
        riskLevel: item.level === "critical" ? "high" : "unknown",
      });
      if (!validateResult.allowed) {
        throw new Error(
          validateResult.reason || "승인 검증이 거절되었습니다. approver를 점검해 주세요.",
        );
      }

      const needsUserApproval =
        validateResult.requiresUserApproval ||
        validateResult.transitionKey === "COMPOUND->CYCLE_END" ||
        item.requiresUserApproval === true;

      if (!needsUserApproval) {
        return {
          transitionKey: validateResult.transitionKey,
          userApproved: false,
        };
      }

      const userApproval = await recordRuntimeUserApproval(
        {
          workdir: normalizedWorkdir,
          workId: item.workId,
          transitionKey: validateResult.transitionKey,
          approved: true,
          note: "dashboard approval inbox",
        },
        {
          userId: approvalActor.trim() || "ceo-user",
          token: approvalToken.trim(),
        },
      );

      return {
        transitionKey: userApproval.transitionKey,
        userApproved: true,
      };
    },
    onMutate: (item) => {
      setActiveApprovalItemId(item.id);
    },
    onSuccess: async (result, item) => {
      setDirectiveMessage(
        result.userApproved
          ? `승인 이벤트 완료: ${result.transitionKey} (사용자 최종 승인 포함)`
          : `승인 이벤트 완료: ${result.transitionKey}`,
      );
      await queryClient.invalidateQueries({
        queryKey: queryKeys.runtime.status(normalizedWorkdir || "none"),
      });
      await queryClient.invalidateQueries({
        queryKey: queryKeys.runtime.orgChart(normalizedWorkdir || "none"),
      });
      await queryClient.invalidateQueries({
        queryKey: queryKeys.runtime.scalingStatus(
          normalizedWorkdir || "none",
          selectedGroupId || "none",
        ),
      });
      setActiveApprovalItemId((current) => (current === item.id ? "" : current));
    },
    onError: (error) => {
      setDirectiveMessage(
        `승인 이벤트 생성 실패: ${toUiErrorMessage(error, "승인 이벤트 생성 중 오류가 발생했습니다.")}`,
      );
      setActiveApprovalItemId("");
    },
    onSettled: () => {
      setActiveApprovalItemId("");
    },
  });

  return {
    activeApprovalItemId,
    approvalActor,
    approvalToken,
    createApprovalEventMutation,
    setApprovalActor,
    setApprovalToken,
  };
}
