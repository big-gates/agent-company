import { useQuery, useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import {
  getModelRouting,
  upsertModelRouting,
  deleteModelRouting,
  getProviderHealth,
  triggerHealthCheck,
  getRoutingAnalytics,
  getProject,
  updateProject,
  getRoutingTimeSeries,
  getAppliedRecommendations,
  rollbackRecommendation,
  getRoutingDecisions,
} from "@/shared/api/project-api";
import type { ModelRoutingRule, ProviderHealthStatus, AppliedRecommendationRecord, RoutingDecision } from "@/shared/api/project-api";
import { RoutingAnalyticsChart } from "./routing-analytics-chart";
import { projectQueryKeys } from "@/shared/api/project-query-keys";

interface ModelRoutingDashboardProps {
  projectId: string;
}

export function ModelRoutingDashboard({ projectId }: ModelRoutingDashboardProps) {
  const queryClient = useQueryClient();
  const [showForm, setShowForm] = useState(false);
  const [editCategory, setEditCategory] = useState("");
  const [formData, setFormData] = useState<{
    category: string;
    preferred_model: string;
    fallback_model: string;
    provider_type: string;
    endpoint: string;
    api_key: string;
    cost_weight: number;
    max_cost_per_task: string;
  }>({
    category: "",
    preferred_model: "",
    fallback_model: "",
    provider_type: "Http",
    endpoint: "",
    api_key: "",
    cost_weight: 0,
    max_cost_per_task: "",
  });

  const projectQuery = useQuery({
    queryKey: projectQueryKeys.projects.detail(projectId),
    queryFn: () => getProject(projectId),
  });

  const autoApplyMutation = useMutation({
    mutationFn: (enabled: boolean) =>
      updateProject(projectId, { settings: { auto_apply_recommendations: enabled } } as Record<string, unknown>),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: projectQueryKeys.projects.detail(projectId),
      });
    },
  });

  const routingQuery = useQuery({
    queryKey: projectQueryKeys.modelRouting.all(projectId),
    queryFn: () => getModelRouting(projectId),
  });

  const healthQuery = useQuery({
    queryKey: projectQueryKeys.providerHealth.all(projectId),
    queryFn: () => getProviderHealth(projectId),
    refetchInterval: 30000,
  });

  const analyticsQuery = useQuery({
    queryKey: projectQueryKeys.routingAnalytics.all(projectId),
    queryFn: () => getRoutingAnalytics(projectId),
  });

  const timeSeriesQuery = useQuery({
    queryKey: projectQueryKeys.routingAnalytics.timeseries(projectId),
    queryFn: () => getRoutingTimeSeries(projectId),
  });

  const appliedQuery = useQuery({
    queryKey: projectQueryKeys.appliedRecommendations.all(projectId),
    queryFn: () => getAppliedRecommendations(projectId),
  });

  const rollbackMutation = useMutation({
    mutationFn: (recId: string) => rollbackRecommendation(projectId, recId),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: projectQueryKeys.appliedRecommendations.all(projectId) });
      queryClient.invalidateQueries({ queryKey: projectQueryKeys.modelRouting.all(projectId) });
      queryClient.invalidateQueries({ queryKey: projectQueryKeys.shadow.recommendations(projectId) });
    },
  });

  const optimizerMutation = useMutation({
    mutationFn: (enabled: boolean) =>
      updateProject(projectId, { settings: { optimizer_enabled: enabled } } as Record<string, unknown>),
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: projectQueryKeys.projects.detail(projectId) });
    },
  });

  const upsertMutation = useMutation({
    mutationFn: (params: { category: string; rule: ModelRoutingRule }) =>
      upsertModelRouting(projectId, params.category, params.rule),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: projectQueryKeys.modelRouting.all(projectId),
      });
      setShowForm(false);
      resetForm();
    },
  });

  const deleteMutation = useMutation({
    mutationFn: (category: string) => deleteModelRouting(projectId, category),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: projectQueryKeys.modelRouting.all(projectId),
      });
    },
  });

  const healthCheckMutation = useMutation({
    mutationFn: () => triggerHealthCheck(projectId),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: projectQueryKeys.providerHealth.all(projectId),
      });
    },
  });

  const routing = routingQuery.data?.routing ?? {};
  const healthStatuses = healthQuery.data?.statuses ?? [];
  const analytics = analyticsQuery.data?.analytics ?? [];

  function resetForm() {
    setEditCategory("");
    setFormData({
      category: "",
      preferred_model: "",
      fallback_model: "",
      provider_type: "Http",
      endpoint: "",
      api_key: "",
      cost_weight: 0,
      max_cost_per_task: "",
    });
  }

  function handleEdit(category: string, rule: ModelRoutingRule) {
    setEditCategory(category);
    setFormData({
      category,
      preferred_model: rule.preferred_model,
      fallback_model: rule.fallback_model ?? "",
      provider_type: rule.provider_type ?? "Cli",
      endpoint: rule.provider_config?.endpoint ?? "",
      api_key: rule.provider_config?.api_key ?? "",
      cost_weight: rule.cost_weight ?? 0,
      max_cost_per_task: rule.max_cost_per_task?.toString() ?? "",
    });
    setShowForm(true);
  }

  function handleSubmit() {
    const cat = editCategory || formData.category;
    if (!cat || !formData.preferred_model) return;

    const rule: ModelRoutingRule = {
      preferred_model: formData.preferred_model,
      fallback_model: formData.fallback_model || undefined,
      provider_type: formData.provider_type || undefined,
      provider_config:
        formData.endpoint
          ? {
              endpoint: formData.endpoint,
              api_key: formData.api_key || undefined,
            }
          : undefined,
      cost_weight: formData.cost_weight || undefined,
      max_cost_per_task: formData.max_cost_per_task ? parseFloat(formData.max_cost_per_task) : undefined,
    };
    upsertMutation.mutate({ category: cat, rule });
  }

  function getHealthForEndpoint(endpoint: string | undefined): ProviderHealthStatus | undefined {
    if (!endpoint) return undefined;
    return healthStatuses.find((s) => s.endpoint === endpoint);
  }

  const inputStyle: React.CSSProperties = {
    padding: "6px 10px",
    border: "1px solid #555",
    borderRadius: "6px",
    background: "#1a1a2e",
    color: "#e0e0e0",
    fontSize: "13px",
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: "16px" }}>
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
        <h4 style={{ margin: 0, color: "#e0e0e0" }}>Model Routing Rules</h4>
        <div style={{ display: "flex", gap: "8px" }}>
          <button
            onClick={() => healthCheckMutation.mutate()}
            disabled={healthCheckMutation.isPending}
            style={{
              padding: "6px 12px",
              background: "#2a4a6b",
              color: "#7eb8ff",
              border: "none",
              borderRadius: "6px",
              cursor: "pointer",
              fontSize: "12px",
            }}
          >
            {healthCheckMutation.isPending ? "Checking..." : "Check Health"}
          </button>
          <label style={{
            display: "flex",
            alignItems: "center",
            gap: "6px",
            color: "#e0e0e0",
            fontSize: "12px",
            cursor: "pointer",
          }}>
            <input
              type="checkbox"
              checked={projectQuery.data?.settings?.auto_apply_recommendations ?? false}
              onChange={(e) => autoApplyMutation.mutate(e.target.checked)}
              title="Auto-apply routing recommendations from shadow analysis"
            />
            Auto-apply
          </label>
          <label style={{
            display: "flex",
            alignItems: "center",
            gap: "6px",
            color: "#e0e0e0",
            fontSize: "12px",
            cursor: "pointer",
          }}>
            <input
              type="checkbox"
              checked={projectQuery.data?.settings?.optimizer_enabled ?? false}
              onChange={(e) => optimizerMutation.mutate(e.target.checked)}
              title="Enable routing optimizer for cost-aware model selection"
            />
            Optimizer
          </label>
          <button
            onClick={() => {
              resetForm();
              setShowForm(true);
            }}
            style={{
              padding: "6px 12px",
              background: "#2a6b3a",
              color: "#7effab",
              border: "none",
              borderRadius: "6px",
              cursor: "pointer",
              fontSize: "12px",
            }}
          >
            + Add Rule
          </button>
        </div>
      </div>

      {/* Routing table */}
      <div style={{ overflowX: "auto" }}>
        <table
          style={{
            width: "100%",
            borderCollapse: "collapse",
            fontSize: "13px",
            color: "#d0d0d0",
          }}
        >
          <thead>
            <tr style={{ borderBottom: "1px solid #444" }}>
              <th style={{ textAlign: "left", padding: "8px" }}>Category</th>
              <th style={{ textAlign: "left", padding: "8px" }}>Preferred Model</th>
              <th style={{ textAlign: "left", padding: "8px" }}>Fallback</th>
              <th style={{ textAlign: "left", padding: "8px" }}>Provider</th>
              <th style={{ textAlign: "left", padding: "8px" }}>Endpoint</th>
              <th style={{ textAlign: "center", padding: "8px" }}>Cost Weight</th>
              <th style={{ textAlign: "center", padding: "8px" }}>Health</th>
              <th style={{ textAlign: "right", padding: "8px" }}>Actions</th>
            </tr>
          </thead>
          <tbody>
            {Object.entries(routing).map(([cat, rule]) => {
              const health = getHealthForEndpoint(rule.provider_config?.endpoint);
              return (
                <tr key={cat} style={{ borderBottom: "1px solid #333" }}>
                  <td style={{ padding: "8px", fontWeight: 600 }}>{cat}</td>
                  <td style={{ padding: "8px" }}>{rule.preferred_model}</td>
                  <td style={{ padding: "8px", color: "#999" }}>
                    {rule.fallback_model ?? "-"}
                  </td>
                  <td style={{ padding: "8px" }}>{rule.provider_type ?? "Cli"}</td>
                  <td
                    style={{
                      padding: "8px",
                      maxWidth: "200px",
                      overflow: "hidden",
                      textOverflow: "ellipsis",
                      whiteSpace: "nowrap",
                    }}
                  >
                    {rule.provider_config?.endpoint ?? "-"}
                  </td>
                  <td style={{ padding: "8px", textAlign: "center" }}>
                    {rule.cost_weight != null ? rule.cost_weight.toFixed(1) : "-"}
                  </td>
                  <td style={{ padding: "8px", textAlign: "center" }}>
                    {health ? (
                      <span title={health.error ?? `${health.latency_ms ?? 0}ms`}>
                        <span
                          style={{
                            display: "inline-block",
                            width: "10px",
                            height: "10px",
                            borderRadius: "50%",
                            background: health.is_healthy ? "#4caf50" : "#f44336",
                          }}
                        />
                        {health.latency_ms != null && (
                          <span style={{ marginLeft: "4px", fontSize: "11px", color: "#999" }}>
                            {health.latency_ms}ms
                          </span>
                        )}
                      </span>
                    ) : (
                      <span style={{ color: "#666" }}>-</span>
                    )}
                  </td>
                  <td style={{ padding: "8px", textAlign: "right" }}>
                    <button
                      onClick={() => handleEdit(cat, rule)}
                      style={{
                        padding: "3px 8px",
                        background: "transparent",
                        color: "#7eb8ff",
                        border: "1px solid #555",
                        borderRadius: "4px",
                        cursor: "pointer",
                        fontSize: "12px",
                        marginRight: "4px",
                      }}
                    >
                      Edit
                    </button>
                    <button
                      onClick={() => deleteMutation.mutate(cat)}
                      style={{
                        padding: "3px 8px",
                        background: "transparent",
                        color: "#ff6b6b",
                        border: "1px solid #555",
                        borderRadius: "4px",
                        cursor: "pointer",
                        fontSize: "12px",
                      }}
                    >
                      Delete
                    </button>
                  </td>
                </tr>
              );
            })}
            {Object.keys(routing).length === 0 && (
              <tr>
                <td colSpan={8} style={{ padding: "16px", textAlign: "center", color: "#666" }}>
                  No routing rules configured. Click "Add Rule" to create one.
                </td>
              </tr>
            )}
          </tbody>
        </table>
      </div>

      {/* Add / Edit form */}
      {showForm && (
        <div
          style={{
            background: "#1a1a2e",
            borderRadius: "8px",
            padding: "16px",
            border: "1px solid #444",
          }}
        >
          <h5 style={{ margin: "0 0 12px", color: "#e0e0e0" }}>
            {editCategory ? `Edit: ${editCategory}` : "Add Routing Rule"}
          </h5>
          <div
            style={{
              display: "grid",
              gridTemplateColumns: "1fr 1fr",
              gap: "10px",
            }}
          >
            {!editCategory && (
              <input
                placeholder="Category (e.g. bug, feature)"
                value={formData.category}
                onChange={(e) => setFormData((d) => ({ ...d, category: e.target.value }))}
                style={inputStyle}
              />
            )}
            <input
              placeholder="Preferred model"
              value={formData.preferred_model}
              onChange={(e) => setFormData((d) => ({ ...d, preferred_model: e.target.value }))}
              style={inputStyle}
            />
            <input
              placeholder="Fallback model (optional)"
              value={formData.fallback_model}
              onChange={(e) => setFormData((d) => ({ ...d, fallback_model: e.target.value }))}
              style={inputStyle}
            />
            <select
              value={formData.provider_type}
              onChange={(e) => setFormData((d) => ({ ...d, provider_type: e.target.value }))}
              style={inputStyle}
            >
              <option value="Cli">CLI</option>
              <option value="Http">HTTP (vLLM / Ollama)</option>
            </select>
            <input
              placeholder="Endpoint URL"
              value={formData.endpoint}
              onChange={(e) => setFormData((d) => ({ ...d, endpoint: e.target.value }))}
              style={inputStyle}
            />
            <input
              placeholder="API Key (optional)"
              type="password"
              value={formData.api_key}
              onChange={(e) => setFormData((d) => ({ ...d, api_key: e.target.value }))}
              style={inputStyle}
            />
            <div>
              <label style={{ color: "#999", fontSize: "12px" }}>
                Cost Weight: {formData.cost_weight.toFixed(1)}
              </label>
              <input
                type="range"
                min="0"
                max="1"
                step="0.1"
                value={formData.cost_weight}
                onChange={(e) =>
                  setFormData((d) => ({ ...d, cost_weight: parseFloat(e.target.value) }))
                }
                style={{ width: "100%" }}
              />
            </div>
            <input
              placeholder="Max cost per task (USD)"
              type="number"
              min="0"
              step="0.01"
              value={formData.max_cost_per_task}
              onChange={(e) => setFormData((d) => ({ ...d, max_cost_per_task: e.target.value }))}
              style={inputStyle}
            />
          </div>
          <div style={{ marginTop: "12px", display: "flex", gap: "8px" }}>
            <button
              onClick={handleSubmit}
              disabled={upsertMutation.isPending}
              style={{
                padding: "6px 16px",
                background: "#2a6b3a",
                color: "#fff",
                border: "none",
                borderRadius: "6px",
                cursor: "pointer",
              }}
            >
              {upsertMutation.isPending ? "Saving..." : "Save"}
            </button>
            <button
              onClick={() => {
                setShowForm(false);
                resetForm();
              }}
              style={{
                padding: "6px 16px",
                background: "transparent",
                color: "#999",
                border: "1px solid #555",
                borderRadius: "6px",
                cursor: "pointer",
              }}
            >
              Cancel
            </button>
          </div>
        </div>
      )}

      {/* Routing Analytics */}
      {analytics.length > 0 && (
        <div>
          <h4 style={{ margin: "0 0 12px", color: "#e0e0e0" }}>Routing Analytics</h4>
          <div style={{ overflowX: "auto" }}>
            <table
              style={{
                width: "100%",
                borderCollapse: "collapse",
                fontSize: "13px",
                color: "#d0d0d0",
              }}
            >
              <thead>
                <tr style={{ borderBottom: "1px solid #444" }}>
                  <th style={{ textAlign: "left", padding: "8px" }}>Model</th>
                  <th style={{ textAlign: "right", padding: "8px" }}>Tasks</th>
                  <th style={{ textAlign: "right", padding: "8px" }}>Avg Cost</th>
                  <th style={{ textAlign: "right", padding: "8px" }}>Total Cost</th>
                  <th style={{ textAlign: "right", padding: "8px" }}>Avg Quality</th>
                  <th style={{ textAlign: "right", padding: "8px" }}>Avg Latency</th>
                </tr>
              </thead>
              <tbody>
                {analytics.map((entry) => (
                  <tr key={entry.model} style={{ borderBottom: "1px solid #333" }}>
                    <td style={{ padding: "8px", fontWeight: 600 }}>{entry.model}</td>
                    <td style={{ padding: "8px", textAlign: "right" }}>{entry.task_count}</td>
                    <td style={{ padding: "8px", textAlign: "right" }}>${entry.avg_cost.toFixed(4)}</td>
                    <td style={{ padding: "8px", textAlign: "right" }}>${entry.total_cost.toFixed(4)}</td>
                    <td style={{ padding: "8px", textAlign: "right" }}>{entry.avg_quality.toFixed(3)}</td>
                    <td style={{ padding: "8px", textAlign: "right" }}>{entry.avg_latency_ms.toFixed(0)}ms</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      )}

      {/* Timeseries Chart */}
      <RoutingAnalyticsChart projectId={projectId} />

      {/* Applied Recommendations History */}
      {(appliedQuery.data?.records?.length ?? 0) > 0 && (
        <div>
          <h4 style={{ margin: "0 0 12px", color: "#e0e0e0" }}>Applied Recommendation History</h4>
          <div style={{ overflowX: "auto" }}>
            <table style={{ width: "100%", borderCollapse: "collapse", fontSize: "13px", color: "#d0d0d0" }}>
              <thead>
                <tr style={{ borderBottom: "1px solid #444" }}>
                  <th style={{ textAlign: "left", padding: "8px" }}>Category</th>
                  <th style={{ textAlign: "left", padding: "8px" }}>Previous</th>
                  <th style={{ textAlign: "left", padding: "8px" }}>New</th>
                  <th style={{ textAlign: "right", padding: "8px" }}>Quality Before</th>
                  <th style={{ textAlign: "left", padding: "8px" }}>Applied</th>
                  <th style={{ textAlign: "center", padding: "8px" }}>Status</th>
                  <th style={{ textAlign: "right", padding: "8px" }}>Actions</th>
                </tr>
              </thead>
              <tbody>
                {appliedQuery.data?.records?.map((rec: AppliedRecommendationRecord) => (
                  <tr key={rec.recommendation_id} style={{ borderBottom: "1px solid #333" }}>
                    <td style={{ padding: "8px", fontWeight: 600 }}>{rec.category}</td>
                    <td style={{ padding: "8px" }}>{rec.previous_model}</td>
                    <td style={{ padding: "8px" }}>{rec.new_model}</td>
                    <td style={{ padding: "8px", textAlign: "right" }}>{rec.quality_before.toFixed(3)}</td>
                    <td style={{ padding: "8px", color: "#888" }}>{new Date(rec.applied_at).toLocaleDateString()}</td>
                    <td style={{ padding: "8px", textAlign: "center" }}>
                      {rec.reverted_at ? (
                        <span style={{ color: "#ff9800", fontSize: "11px" }}>Reverted</span>
                      ) : (
                        <span style={{ color: "#7effab", fontSize: "11px" }}>Active</span>
                      )}
                    </td>
                    <td style={{ padding: "8px", textAlign: "right" }}>
                      {!rec.reverted_at && (
                        <button
                          onClick={() => rollbackMutation.mutate(rec.recommendation_id)}
                          disabled={rollbackMutation.isPending}
                          style={{
                            padding: "3px 8px",
                            background: "#6b2a2a",
                            color: "#ff6b6b",
                            border: "none",
                            borderRadius: "4px",
                            cursor: "pointer",
                            fontSize: "12px",
                          }}
                        >
                          Rollback
                        </button>
                      )}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      )}
      {/* Recent Routing Decisions */}
      <RecentRoutingDecisions projectId={projectId} />
    </div>
  );
}

function RecentRoutingDecisions({ projectId }: { projectId: string }) {
  const decisionsQuery = useQuery({
    queryKey: projectQueryKeys.routingDecisions.all(projectId),
    queryFn: () => getRoutingDecisions(projectId, 20),
    refetchInterval: 30000,
  });

  const decisions = decisionsQuery.data?.decisions ?? [];

  if (decisions.length === 0) return null;

  function formatReason(d: RoutingDecision): string {
    const r = d.selection_reason;
    switch (r.type) {
      case "Optimizer":
        return `Optimizer (score: ${r.score?.toFixed(2)}, cost_w: ${r.cost_weight?.toFixed(2)})`;
      case "Experiment":
        return `A/B ${r.variant} (${r.experiment_id?.slice(0, 8)})`;
      case "CategoryRule":
        return `Rule: ${r.category}`;
      default:
        return "Default";
    }
  }

  return (
    <div style={{ marginTop: "20px" }}>
      <h4 style={{ color: "#e0e0e0", fontSize: "14px", marginBottom: "8px" }}>
        Recent Routing Decisions
      </h4>
      <div style={{ overflowX: "auto" }}>
        <table style={{ width: "100%", borderCollapse: "collapse", fontSize: "12px" }}>
          <thead>
            <tr style={{ borderBottom: "1px solid #333" }}>
              <th style={thStyle}>Task ID</th>
              <th style={thStyle}>Model</th>
              <th style={thStyle}>Reason</th>
              <th style={thStyle}>Difficulty</th>
              <th style={thStyle}>Time</th>
            </tr>
          </thead>
          <tbody>
            {decisions.slice().reverse().map((d) => (
              <tr key={`${d.task_id}-${d.timestamp}`} style={{ borderBottom: "1px solid #222" }}>
                <td style={tdStyle}>{d.task_id.slice(0, 12)}</td>
                <td style={tdStyle}>{d.selected_model}</td>
                <td style={tdStyle}>{formatReason(d)}</td>
                <td style={tdStyle}>{d.difficulty_level}</td>
                <td style={{ ...tdStyle, color: "#888" }}>
                  {new Date(d.timestamp).toLocaleTimeString()}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </div>
  );
}

const thStyle: React.CSSProperties = {
  padding: "6px 8px",
  textAlign: "left",
  color: "#999",
  fontWeight: 500,
};

const tdStyle: React.CSSProperties = {
  padding: "6px 8px",
  color: "#e0e0e0",
};
