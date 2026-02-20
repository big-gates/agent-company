import { useEffect, useMemo, useState } from "react";
import { useMutation, useQuery } from "@tanstack/react-query";

import {
  getRuntimeOrgChart,
  validateRuntimeApproval,
} from "@/features/runtime-control/api/runtime-api";
import type { RuntimeApprovalValidateResult } from "@/features/runtime-control/model/runtime-types";
import { useRuntimeControlStore } from "@/features/runtime-control/store/runtime-control-store";
import { queryKeys } from "@/shared/api/query-keys";
import { PageShell } from "@/shared/ui/components/page-shell";
import { usePageTitle } from "@/shared/ui/hooks/use-page-title";
import { cn } from "@/shared/utils/cn";

const ORG_LEVEL_ORDER: Array<"chief" | "lead" | "member"> = ["chief", "lead", "member"];

function getMutationErrorMessage(error: unknown) {
  if (error instanceof Error) {
    return error.message;
  }
  return "전결 검증 요청에 실패했습니다.";
}

export function OrganizationPage() {
  usePageTitle("회사 조직도/전결");

  const { workdir } = useRuntimeControlStore();
  const normalizedWorkdir = workdir.trim();
  const [selectedTransitionKey, setSelectedTransitionKey] = useState("");
  const [selectedApproverAgentId, setSelectedApproverAgentId] = useState("");
  const [validationResult, setValidationResult] =
    useState<RuntimeApprovalValidateResult | null>(null);

  const orgChartQuery = useQuery({
    queryKey: queryKeys.runtime.orgChart(normalizedWorkdir || "none"),
    queryFn: () => getRuntimeOrgChart(normalizedWorkdir),
    enabled: !!normalizedWorkdir,
    staleTime: 30_000,
    refetchOnWindowFocus: false,
  });

  const rules = orgChartQuery.data?.approvalRules ?? [];
  const nodes = orgChartQuery.data?.nodes ?? [];

  const nodeById = useMemo(
    () => new Map(nodes.map((node) => [node.agentId, node])),
    [nodes],
  );

  const nodesByLevel = useMemo(() => {
    const grouped: Record<string, typeof nodes> = {
      chief: [],
      lead: [],
      member: [],
    };

    nodes.forEach((node) => {
      grouped[node.orgLevel].push(node);
    });

    return grouped;
  }, [nodes]);

  const selectedRule = useMemo(
    () => rules.find((rule) => rule.transitionKey === selectedTransitionKey) ?? null,
    [rules, selectedTransitionKey],
  );

  useEffect(() => {
    if (rules.length === 0) {
      setSelectedTransitionKey("");
      return;
    }

    const hasSelected = rules.some((rule) => rule.transitionKey === selectedTransitionKey);
    if (!hasSelected) {
      setSelectedTransitionKey(rules[0]!.transitionKey);
      setValidationResult(null);
    }
  }, [rules, selectedTransitionKey]);

  useEffect(() => {
    if (nodes.length === 0) {
      setSelectedApproverAgentId("");
      return;
    }

    const requiredLevels = selectedRule?.requiredOrgLevels ?? [];
    const preferredNodes =
      requiredLevels.length > 0
        ? nodes.filter((node) => requiredLevels.includes(node.orgLevel))
        : nodes;
    const fallbackNode = preferredNodes[0] ?? nodes[0];
    if (!fallbackNode) {
      return;
    }

    const hasSelected = nodes.some((node) => node.agentId === selectedApproverAgentId);
    if (!hasSelected) {
      setSelectedApproverAgentId(fallbackNode.agentId);
      setValidationResult(null);
    }
  }, [nodes, selectedApproverAgentId, selectedRule]);

  const validateMutation = useMutation({
    mutationFn: validateRuntimeApproval,
    onSuccess: (response) => {
      setValidationResult(response);
    },
  });

  const handleValidate = (event: React.FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (!normalizedWorkdir || !selectedRule || !selectedApproverAgentId) {
      return;
    }

    validateMutation.mutate({
      workdir: normalizedWorkdir,
      fromStage: selectedRule.fromStage,
      toStage: selectedRule.toStage,
      approverAgentId: selectedApproverAgentId,
    });
  };

  return (
    <PageShell
      title="회사 조직도 / 전결 규정"
      description="orgLevel(chief|lead|member) 기반 조직도와 단계 전결 검증을 함께 관리합니다."
    >
      {!normalizedWorkdir ? (
        <section className="section-card">
          <p className="runtime-error">
            전결 검증을 사용하려면 사이드바에서 워킹 디렉터리를 먼저 선택해 주세요.
          </p>
        </section>
      ) : null}

      {normalizedWorkdir ? (
        <>
          <section className="section-card org-chart-panel">
            <div className="org-chart-header">
              <h3>회사 조직도</h3>
              <p>정렬 기준: chief → lead → member</p>
            </div>

            {orgChartQuery.isPending ? <p>조직도 로딩 중...</p> : null}
            {orgChartQuery.isError ? (
              <p className="runtime-error">조직도 데이터를 불러오지 못했습니다.</p>
            ) : null}

            {orgChartQuery.data ? (
              <div className="org-chart-lanes">
                {ORG_LEVEL_ORDER.map((level) => {
                  const levelNodes = nodesByLevel[level] ?? [];
                  return (
                    <section key={level} className="org-chart-lane">
                      <div className="org-chart-lane-header">
                        <h4>{level}</h4>
                        <span>{levelNodes.length}</span>
                      </div>

                      {levelNodes.length === 0 ? (
                        <p className="org-chart-empty">등록된 에이전트가 없습니다.</p>
                      ) : (
                        <ul className="org-chart-list">
                          {levelNodes.map((node) => {
                            const managerName = node.reportsTo
                              ? nodeById.get(node.reportsTo)?.displayName ?? node.reportsTo
                              : "없음";
                            return (
                              <li key={node.agentId} className="org-chart-card">
                                <div className="org-chart-card-header">
                                  <strong>{node.displayName}</strong>
                                  <span className="badge">{node.agentType}</span>
                                </div>
                                <p className="org-chart-role">{node.roleName}</p>
                                <p className="org-chart-meta">보고 대상: {managerName}</p>
                                <p className="org-chart-meta">
                                  전결 가능: {node.approvableTransitions.length}
                                </p>
                              </li>
                            );
                          })}
                        </ul>
                      )}
                    </section>
                  );
                })}
              </div>
            ) : null}
          </section>

          <section className="section-card">
            <h3>전결 규정 매트릭스</h3>
            {rules.length === 0 ? (
              <p>정의된 전결 규정이 없습니다.</p>
            ) : (
              <div className="approval-rule-list">
                {rules.map((rule) => (
                  <article key={rule.transitionKey} className="approval-rule-item">
                    <h4>{rule.transitionKey}</h4>
                    <p>
                      필요 레벨:{" "}
                      {rule.requiredOrgLevels.length > 0
                        ? rule.requiredOrgLevels.join(", ")
                        : "-"}
                    </p>
                    <p>
                      최종 사용자 승인: {rule.requiresUserApproval ? "필요" : "불필요"}
                    </p>
                  </article>
                ))}
              </div>
            )}
          </section>

          <section className="section-card approval-validator">
            <h3>전결 검증</h3>

            <form className="approval-check-form" onSubmit={handleValidate}>
              <div className="form-field">
                <label htmlFor="approval-transition">전환</label>
                <select
                  id="approval-transition"
                  value={selectedTransitionKey}
                  onChange={(event) => {
                    setSelectedTransitionKey(event.target.value);
                    setValidationResult(null);
                  }}
                >
                  {rules.map((rule) => (
                    <option key={rule.transitionKey} value={rule.transitionKey}>
                      {rule.fromStage} → {rule.toStage}
                    </option>
                  ))}
                </select>
              </div>

              <div className="form-field">
                <label htmlFor="approval-approver">승인자</label>
                <select
                  id="approval-approver"
                  value={selectedApproverAgentId}
                  onChange={(event) => {
                    setSelectedApproverAgentId(event.target.value);
                    setValidationResult(null);
                  }}
                >
                  {nodes.map((node) => (
                    <option key={node.agentId} value={node.agentId}>
                      {node.displayName} ({node.orgLevel} / {node.roleName})
                    </option>
                  ))}
                </select>
              </div>

              <button
                className="button"
                type="submit"
                disabled={
                  validateMutation.isPending ||
                  !selectedRule ||
                  !selectedApproverAgentId
                }
              >
                {validateMutation.isPending ? "검증 중..." : "전결 검증"}
              </button>
            </form>

            {validateMutation.isError ? (
              <p className="runtime-error">{getMutationErrorMessage(validateMutation.error)}</p>
            ) : null}

            {validationResult ? (
              <article
                className={cn(
                  "approval-result",
                  validationResult.allowed ? "allowed" : "denied",
                )}
              >
                <h4>
                  {validationResult.allowed ? "검증 통과" : "검증 실패"} ·{" "}
                  {validationResult.transitionKey}
                </h4>
                <p>{validationResult.reason}</p>
                <p>
                  필요 레벨: {validationResult.requiredOrgLevels.join(", ")}
                </p>
                <p>
                  최종 사용자 승인:{" "}
                  {validationResult.requiresUserApproval ? "필요" : "불필요"}
                </p>
              </article>
            ) : null}
          </section>
        </>
      ) : null}
    </PageShell>
  );
}
