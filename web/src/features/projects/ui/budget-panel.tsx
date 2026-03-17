import { useQuery, useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import {
  getBudget,
  updateBudget,
  estimateTaskCost,
} from "@/shared/api/project-api";
import type { BudgetConfig } from "@/shared/api/project-api";
import { projectQueryKeys } from "@/shared/api/project-query-keys";

interface BudgetPanelProps {
  projectId: string;
}

export function BudgetPanel({ projectId }: BudgetPanelProps) {
  const queryClient = useQueryClient();
  const [editing, setEditing] = useState(false);
  const [form, setForm] = useState<BudgetConfig>({
    monthly_limit_usd: null,
    per_task_limit_usd: null,
    alert_threshold_pct: 0.8,
    enforcement_mode: "soft",
  });

  const budgetQuery = useQuery({
    queryKey: projectQueryKeys.budget.status(projectId),
    queryFn: () => getBudget(projectId),
  });

  const updateMutation = useMutation({
    mutationFn: (config: BudgetConfig) => updateBudget(projectId, config),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: projectQueryKeys.budget.status(projectId),
      });
      setEditing(false);
    },
  });

  const data = budgetQuery.data;
  const status = data?.status;
  const config = data?.budget_config;

  function startEdit() {
    if (config) {
      setForm({ ...config });
    }
    setEditing(true);
  }

  const usagePct = status?.usage_pct ?? 0;
  const barColor = status?.exceeded
    ? "#f44336"
    : status?.alert
      ? "#ff9800"
      : "#4caf50";

  const inputStyle: React.CSSProperties = {
    padding: "6px 10px",
    border: "1px solid #555",
    borderRadius: "6px",
    background: "#1a1a2e",
    color: "#e0e0e0",
    fontSize: "13px",
    width: "100%",
  };

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: "16px" }}>
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
        <h4 style={{ margin: 0, color: "#e0e0e0" }}>Project Budget</h4>
        <button
          onClick={startEdit}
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
          Configure
        </button>
      </div>

      {status && (
        <div
          style={{
            background: "#1a1a2e",
            borderRadius: "8px",
            padding: "16px",
            border: `1px solid ${status.exceeded ? "#f44336" : "#333"}`,
          }}
        >
          <div style={{ display: "flex", justifyContent: "space-between", marginBottom: "8px" }}>
            <span style={{ color: "#aaa", fontSize: "13px" }}>
              Monthly Usage
            </span>
            <span style={{ color: "#e0e0e0", fontSize: "13px", fontWeight: 600 }}>
              ${status.monthly_total.toFixed(2)}
              {status.monthly_limit != null && (
                <span style={{ color: "#888" }}> / ${status.monthly_limit.toFixed(2)}</span>
              )}
            </span>
          </div>

          {status.monthly_limit != null && (
            <div
              style={{
                height: "8px",
                background: "#333",
                borderRadius: "4px",
                overflow: "hidden",
                marginBottom: "8px",
              }}
            >
              <div
                style={{
                  width: `${Math.min(usagePct * 100, 100)}%`,
                  height: "100%",
                  background: barColor,
                  borderRadius: "4px",
                  transition: "width 0.3s",
                }}
              />
            </div>
          )}

          <div style={{ display: "flex", gap: "16px", fontSize: "12px", color: "#999" }}>
            <span>Mode: {config?.enforcement_mode ?? "soft"}</span>
            <span>Alert at: {((config?.alert_threshold_pct ?? 0.8) * 100).toFixed(0)}%</span>
            {config?.per_task_limit_usd != null && (
              <span>Per-task limit: ${config.per_task_limit_usd.toFixed(2)}</span>
            )}
          </div>

          {status.exceeded && (
            <div style={{
              marginTop: "8px",
              padding: "6px 12px",
              background: "#f4433622",
              color: "#ff6b6b",
              borderRadius: "6px",
              fontSize: "12px",
              fontWeight: 600,
            }}>
              Budget exceeded!
              {config?.enforcement_mode === "hard" && " New tasks will be blocked."}
            </div>
          )}
          {!status.exceeded && status.alert && (
            <div style={{
              marginTop: "8px",
              padding: "6px 12px",
              background: "#ff980022",
              color: "#ffb347",
              borderRadius: "6px",
              fontSize: "12px",
            }}>
              Approaching budget limit ({(usagePct * 100).toFixed(0)}%)
            </div>
          )}
        </div>
      )}

      {!status && !budgetQuery.isLoading && (
        <div style={{ padding: "24px", textAlign: "center", color: "#666" }}>
          No budget configured. Click "Configure" to set limits.
        </div>
      )}

      {editing && (
        <div
          style={{
            background: "#1a1a2e",
            borderRadius: "8px",
            padding: "16px",
            border: "1px solid #444",
          }}
        >
          <h5 style={{ margin: "0 0 12px", color: "#e0e0e0" }}>Budget Settings</h5>
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "10px" }}>
            <div>
              <label style={{ color: "#999", fontSize: "12px" }}>Monthly Limit (USD)</label>
              <input
                type="number"
                min="0"
                step="1"
                placeholder="No limit"
                value={form.monthly_limit_usd ?? ""}
                onChange={(e) =>
                  setForm((f) => ({
                    ...f,
                    monthly_limit_usd: e.target.value ? parseFloat(e.target.value) : null,
                  }))
                }
                style={inputStyle}
              />
            </div>
            <div>
              <label style={{ color: "#999", fontSize: "12px" }}>Per-Task Limit (USD)</label>
              <input
                type="number"
                min="0"
                step="0.01"
                placeholder="No limit"
                value={form.per_task_limit_usd ?? ""}
                onChange={(e) =>
                  setForm((f) => ({
                    ...f,
                    per_task_limit_usd: e.target.value ? parseFloat(e.target.value) : null,
                  }))
                }
                style={inputStyle}
              />
            </div>
            <div>
              <label style={{ color: "#999", fontSize: "12px" }}>
                Alert Threshold: {(form.alert_threshold_pct * 100).toFixed(0)}%
              </label>
              <input
                type="range"
                min="0.1"
                max="1"
                step="0.05"
                value={form.alert_threshold_pct}
                onChange={(e) =>
                  setForm((f) => ({ ...f, alert_threshold_pct: parseFloat(e.target.value) }))
                }
                style={{ width: "100%" }}
              />
            </div>
            <div>
              <label style={{ color: "#999", fontSize: "12px" }}>Enforcement Mode</label>
              <select
                value={form.enforcement_mode}
                onChange={(e) =>
                  setForm((f) => ({
                    ...f,
                    enforcement_mode: e.target.value as "soft" | "hard",
                  }))
                }
                style={inputStyle}
              >
                <option value="soft">Soft (warn only)</option>
                <option value="hard">Hard (block tasks)</option>
              </select>
            </div>
          </div>
          <div style={{ marginTop: "12px", display: "flex", gap: "8px" }}>
            <button
              onClick={() => updateMutation.mutate(form)}
              disabled={updateMutation.isPending}
              style={{
                padding: "6px 16px",
                background: "#2a6b3a",
                color: "#fff",
                border: "none",
                borderRadius: "6px",
                cursor: "pointer",
              }}
            >
              {updateMutation.isPending ? "Saving..." : "Save"}
            </button>
            <button
              onClick={() => setEditing(false)}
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
      {/* Cost Estimator */}
      <CostEstimator projectId={projectId} />
    </div>
  );
}

function CostEstimator({ projectId }: { projectId: string }) {
  const [model, setModel] = useState("claude-sonnet");
  const [description, setDescription] = useState("");
  const [estimate, setEstimate] = useState<{
    estimated_cost_usd: number;
    estimated_tokens_in: number;
    estimated_tokens_out: number;
    would_exceed_per_task: boolean;
    would_exceed_monthly: boolean;
  } | null>(null);
  const [loading, setLoading] = useState(false);

  async function handleEstimate() {
    if (!description.trim()) return;
    setLoading(true);
    try {
      const res = await estimateTaskCost(projectId, model, description);
      setEstimate(res.estimate);
    } catch {
      setEstimate(null);
    }
    setLoading(false);
  }

  return (
    <div style={{ marginTop: "16px", padding: "12px", background: "rgba(255,255,255,0.03)", borderRadius: "8px" }}>
      <h4 style={{ margin: "0 0 8px 0", fontSize: "13px", color: "#e0e0e0" }}>Cost Estimator</h4>
      <div style={{ display: "flex", gap: "8px", flexWrap: "wrap", alignItems: "flex-end" }}>
        <div>
          <label style={{ fontSize: "11px", color: "#999", display: "block", marginBottom: "2px" }}>Model</label>
          <select
            value={model}
            onChange={(e) => setModel(e.target.value)}
            style={{
              padding: "5px 8px",
              background: "#1a1a2e",
              color: "#e0e0e0",
              border: "1px solid #555",
              borderRadius: "4px",
              fontSize: "12px",
            }}
          >
            <option value="claude-opus">claude-opus</option>
            <option value="claude-sonnet">claude-sonnet</option>
            <option value="claude-haiku">claude-haiku</option>
            <option value="gpt-4">gpt-4</option>
            <option value="gpt-3.5">gpt-3.5</option>
          </select>
        </div>
        <div style={{ flex: 1, minWidth: "200px" }}>
          <label style={{ fontSize: "11px", color: "#999", display: "block", marginBottom: "2px" }}>Task Description</label>
          <input
            type="text"
            value={description}
            onChange={(e) => setDescription(e.target.value)}
            placeholder="Describe the task..."
            style={{
              width: "100%",
              padding: "5px 8px",
              background: "#1a1a2e",
              color: "#e0e0e0",
              border: "1px solid #555",
              borderRadius: "4px",
              fontSize: "12px",
            }}
          />
        </div>
        <button
          onClick={handleEstimate}
          disabled={loading || !description.trim()}
          style={{
            padding: "5px 12px",
            background: "#2196f3",
            color: "#fff",
            border: "none",
            borderRadius: "4px",
            cursor: "pointer",
            fontSize: "12px",
            opacity: loading || !description.trim() ? 0.5 : 1,
          }}
        >
          {loading ? "..." : "Estimate"}
        </button>
      </div>
      {estimate && (
        <div style={{ marginTop: "8px", fontSize: "12px", color: "#e0e0e0" }}>
          <span>
            Estimated: <strong style={{ color: "#90caf9" }}>${estimate.estimated_cost_usd.toFixed(4)}</strong>
            {" "}({estimate.estimated_tokens_in} in / {estimate.estimated_tokens_out} out tokens)
          </span>
          {estimate.would_exceed_per_task && (
            <span style={{ color: "#f44336", marginLeft: "8px" }}>Exceeds per-task limit</span>
          )}
          {estimate.would_exceed_monthly && (
            <span style={{ color: "#ff9800", marginLeft: "8px" }}>Would exceed monthly budget</span>
          )}
        </div>
      )}
    </div>
  );
}
