import { useEffect, useMemo, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import {
  getRuntimeOrgChart,
  validateRuntimeApproval,
} from "@/features/runtime-control/api/runtime-api";
import { updateAgent } from "@/features/agent-management/api/agents-api";
import type { Agent } from "@/features/agent-management/model/types";
import type {
  RuntimeApprovalValidateResult,
  RuntimeOperatingMode,
} from "@/features/runtime-control/model/runtime-types";
import { useRuntimeControlStore } from "@/features/runtime-control/store/runtime-control-store";
import { queryKeys } from "@/shared/api/query-keys";
import { usePageTitle } from "@/shared/ui/hooks/use-page-title";
import { cn } from "@/shared/utils/cn";

const ORG_LEVEL_ORDER: Array<"chief" | "lead" | "member"> = ["chief", "lead", "member"];

function getMutationErrorMessage(error: unknown) {
  if (error instanceof Error) {
    return error.message;
  }
  return "전결 검증 요청에 실패했습니다.";
}

function getOperatingModeLabel(mode: RuntimeOperatingMode) {
  if (mode === "silicon-valley") {
    return "silicon-valley (속도 중심)";
  }

  return "governed (거버넌스 중심)";
}

function getOperatingModeDescription(mode: RuntimeOperatingMode) {
  if (mode === "silicon-valley") {
    return "저위험 전환은 lead/member 위임 규칙으로 계산됩니다.";
  }

  return "조직 승인 통제 중심 규칙으로 계산됩니다.";
}

export function OrganizationPage() {
  usePageTitle("회사 조직도/전결");

  const { workdir } = useRuntimeControlStore();
  const normalizedWorkdir = workdir.trim();
  const [selectedTransitionKey, setSelectedTransitionKey] = useState("");
  const [selectedApproverAgentId, setSelectedApproverAgentId] = useState("");
  const [workIdInput, setWorkIdInput] = useState("");
  const [selectedRiskLevel, setSelectedRiskLevel] = useState<
    "low" | "high" | "unknown"
  >("unknown");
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

  const queryClient = useQueryClient();
  const updateMutation = useMutation({
    mutationFn: (args: { agentId: string; updates: Partial<Agent> }) => 
      updateAgent(normalizedWorkdir, args.agentId, args.updates),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: queryKeys.runtime.orgChart(normalizedWorkdir) });
      void queryClient.invalidateQueries({ queryKey: queryKeys.agents.list(normalizedWorkdir) });
      void queryClient.invalidateQueries({
        queryKey: ["runtime", "scaling-status", normalizedWorkdir],
      });
    },
  });

  const handleUpdateSupervisor = (agentId: string, supervisorId: string) => {
    updateMutation.mutate({ 
      agentId, 
      updates: { reportsTo: supervisorId === "none" ? null : supervisorId } 
    });
  };

  const handleValidate = (event: React.FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (!normalizedWorkdir || !selectedRule || !selectedApproverAgentId) {
      return;
    }
    const normalizedWorkId = workIdInput.trim();
    if (!normalizedWorkId) {
      return;
    }

    validateMutation.mutate({
      workdir: normalizedWorkdir,
      workId: normalizedWorkId,
      fromStage: selectedRule.fromStage,
      toStage: selectedRule.toStage,
      approverAgentId: selectedApproverAgentId,
      riskLevel: selectedRiskLevel,
    });
  };

  return (
    <div style={{ padding: "32px", display: "grid", gap: "24px" }}>
      <div style={{ marginBottom: "8px" }}>
        <h2 style={{ fontSize: "28px", fontWeight: "800", color: "var(--ac-ref-color-white)", margin: 0 }}>Company Organization</h2>
        <p style={{ color: "var(--ac-ref-color-slate400)", fontSize: "14px", marginTop: "8px" }}>조직도와 전결 규정 매트릭스</p>
      </div>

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
              <div style={{ display: "flex", flexDirection: "column", gap: "40px", alignItems: "center" }}>
                {ORG_LEVEL_ORDER.map((level) => {
                  const levelNodes = nodesByLevel[level] ?? [];
                  if (levelNodes.length === 0) return null;

                  return (
                    <section 
                      key={level} 
                      style={{ 
                        width: "100%",
                        display: "flex", 
                        flexDirection: "column", 
                        alignItems: "center",
                        gap: "20px"
                      }}
                    >
                      {/* 계층 구분선 및 라벨 */}
                      <div style={{ 
                        width: "100%", 
                        display: "flex", 
                        alignItems: "center", 
                        gap: "16px",
                        marginBottom: "8px"
                      }}>
                        <div style={{ height: "1px", flex: 1, background: "linear-gradient(90deg, transparent, rgba(255,255,255,0.1))" }} />
                        <span style={{ 
                          fontSize: "12px", 
                          fontWeight: "800", 
                          color: "var(--ac-ref-color-violet400)", 
                          textTransform: "uppercase",
                          letterSpacing: "2px",
                          background: "rgba(139, 92, 246, 0.1)",
                          padding: "4px 12px",
                          borderRadius: "20px",
                          border: "1px solid rgba(139, 92, 246, 0.2)"
                        }}>
                          {level} Layer
                        </span>
                        <div style={{ height: "1px", flex: 1, background: "linear-gradient(90deg, rgba(255,255,255,0.1), transparent)" }} />
                      </div>

                      <ul style={{ 
                        listStyle: "none", 
                        margin: 0, 
                        padding: 0, 
                        display: "flex", 
                        flexWrap: "wrap", 
                        justifyContent: "center", 
                        gap: "20px",
                        width: "100%"
                      }}>
                        {levelNodes.map((node) => {
                          const managerName = node.reportsTo
                            ? nodeById.get(node.reportsTo)?.displayName ?? node.reportsTo
                            : "CEO";
                          return (
                            <li 
                              key={node.agentId} 
                              className="org-chart-card"
                              style={{
                                width: level === "chief" ? "320px" : "280px",
                                background: level === "chief" 
                                  ? "rgba(139, 92, 246, 0.1)" 
                                  : "rgba(30, 41, 59, 0.6)",
                                border: level === "chief"
                                  ? "1px solid rgba(139, 92, 246, 0.3)"
                                  : "1px solid rgba(255, 255, 255, 0.08)",
                                borderRadius: "16px",
                                padding: "20px",
                                backdropFilter: "blur(10px)",
                                boxShadow: level === "chief"
                                  ? "0 10px 30px rgba(139, 92, 246, 0.15)"
                                  : "0 4px 20px rgba(0, 0, 0, 0.2)",
                                transition: "transform 0.2s ease"
                              }}
                            >
                              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: "12px" }}>
                                <strong style={{ 
                                  fontSize: level === "chief" ? "18px" : "16px",
                                  color: "var(--ac-ref-color-white)" 
                                }}>{node.displayName}</strong>
                                <span 
                                  className="badge"
                                  style={{
                                    background: "rgba(255, 255, 255, 0.05)",
                                    color: "var(--ac-ref-color-slate300)",
                                    fontSize: "10px",
                                    padding: "2px 8px",
                                    borderRadius: "6px"
                                  }}
                                >
                                  {node.agentType}
                                </span>
                              </div>
                              <p style={{ 
                                margin: 0, 
                                fontSize: "14px", 
                                color: "var(--ac-ref-color-violet400)", 
                                fontWeight: "600" 
                              }}>{node.roleName}</p>
                              <div style={{ 
                                marginTop: "12px", 
                                paddingTop: "12px", 
                                borderTop: "1px solid rgba(255,255,255,0.05)",
                                display: "flex",
                                flexDirection: "column",
                                gap: "4px"
                              }}>
                                <span style={{ fontSize: "11px", color: "var(--ac-ref-color-slate500)" }}>Reports to</span>
                                <select 
                                  style={{
                                    fontSize: "12px",
                                    padding: "4px 8px",
                                    background: "rgba(15, 23, 42, 0.5)",
                                    color: "var(--ac-ref-color-slate200)",
                                    border: "1px solid rgba(255, 255, 255, 0.1)",
                                    borderRadius: "6px",
                                    width: "100%",
                                    cursor: "pointer"
                                  }}
                                  value={node.reportsTo || "none"}
                                  onChange={(e) => handleUpdateSupervisor(node.agentId, e.target.value)}
                                  disabled={updateMutation.isPending}
                                >
                                  <option value="none">CEO (No Parent)</option>
                                  {nodes
                                    .filter(n => n.agentId !== node.agentId)
                                    .map(n => (
                                      <option key={n.agentId} value={n.agentId}>
                                        {n.displayName} ({n.roleName})
                                      </option>
                                    ))
                                  }
                                </select>
                              </div>
                            </li>
                          );
                        })}
                      </ul>
                    </section>
                  );
                })}
              </div>
            ) : null}
          </section>

          <section className="section-card">
            <div className="approval-rule-header">
              <h3>전결 규정 매트릭스</h3>
              {orgChartQuery.data ? (
                <div className="operating-mode-badge-group">
                  <span className="badge">{getOperatingModeLabel(orgChartQuery.data.operatingMode)}</span>
                  <p>{getOperatingModeDescription(orgChartQuery.data.operatingMode)}</p>
                </div>
              ) : null}
            </div>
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

              <div className="form-field">
                <label htmlFor="approval-work-id">work-id (필수)</label>
                <input
                  id="approval-work-id"
                  value={workIdInput}
                  onChange={(event) => {
                    setWorkIdInput(event.target.value);
                    setValidationResult(null);
                  }}
                  placeholder="landing-auth-r3"
                />
              </div>

              <div className="form-field">
                <label htmlFor="approval-risk-level">리스크 레벨</label>
                <select
                  id="approval-risk-level"
                  value={selectedRiskLevel}
                  onChange={(event) => {
                    setSelectedRiskLevel(
                      event.target.value as "low" | "high" | "unknown",
                    );
                    setValidationResult(null);
                  }}
                >
                  <option value="unknown">unknown</option>
                  <option value="low">low</option>
                  <option value="high">high</option>
                </select>
              </div>

              <button
                className="button"
                type="submit"
                disabled={
                  validateMutation.isPending ||
                  !selectedRule ||
                  !selectedApproverAgentId ||
                  !workIdInput.trim()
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
                style={{
                  marginTop: "20px",
                  padding: "20px",
                  borderRadius: "16px",
                  backdropFilter: "blur(20px)",
                  border: validationResult.allowed 
                    ? "1px solid var(--ac-ref-color-emerald500)" 
                    : "1px solid var(--ac-ref-color-red500)",
                  boxShadow: validationResult.allowed
                    ? "0 0 30px rgba(16, 185, 129, 0.2)"
                    : "0 0 30px rgba(239, 68, 68, 0.2)",
                  background: validationResult.allowed
                    ? "rgba(16, 185, 129, 0.05)"
                    : "rgba(239, 68, 68, 0.05)",
                }}
              >
                <h4 style={{ 
                  color: validationResult.allowed ? "var(--ac-ref-color-emerald400)" : "var(--ac-ref-color-red500)",
                  fontSize: "18px",
                  fontWeight: "800",
                  margin: "0 0 12px 0",
                  display: "flex",
                  alignItems: "center",
                  gap: "8px"
                }}>
                  {validationResult.allowed ? "✅ APPROVAL GRANTED" : "❌ ACCESS DENIED"}
                  <span style={{ fontSize: "12px", color: "var(--ac-ref-color-slate400)", fontWeight: "400" }}>· {validationResult.transitionKey}</span>
                </h4>
                <p style={{ color: "var(--ac-ref-color-white)", fontSize: "14px", margin: "0 0 16px 0", lineHeight: "1.6" }}>{validationResult.reason}</p>
                
                <div style={{ display: "flex", gap: "12px" }}>
                  <div style={{ background: "rgba(255,255,255,0.05)", padding: "4px 10px", borderRadius: "8px", fontSize: "12px" }}>
                    <span style={{ color: "var(--ac-ref-color-slate400)" }}>Required: </span>
                    <span style={{ color: "var(--ac-ref-color-white)" }}>{validationResult.requiredOrgLevels.join(", ")}</span>
                  </div>
                  <div style={{ background: "rgba(255,255,255,0.05)", padding: "4px 10px", borderRadius: "8px", fontSize: "12px" }}>
                    <span style={{ color: "var(--ac-ref-color-slate400)" }}>User Auth: </span>
                    <span style={{ color: "var(--ac-ref-color-white)" }}>{validationResult.requiresUserApproval ? "REQUIRED" : "NOT NEEDED"}</span>
                  </div>
                </div>
              </article>
            ) : null}
          </section>
        </>
      ) : null}
    </div>
  );
}
