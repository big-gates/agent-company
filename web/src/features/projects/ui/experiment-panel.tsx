import { useQuery, useMutation, useQueryClient } from "@tanstack/react-query";
import { useState } from "react";
import {
  listExperiments,
  createExperiment,
  startExperiment,
  stopExperiment,
  toggleExperimentAutoPromote,
} from "@/shared/api/project-api";
import type {
  ABExperiment,
  ExperimentStatus,
} from "@/shared/api/project-api";
import { projectQueryKeys } from "@/shared/api/project-query-keys";

interface ExperimentPanelProps {
  projectId: string;
}

const statusColors: Record<ExperimentStatus, string> = {
  draft: "#888",
  running: "#4caf50",
  completed: "#2196f3",
  cancelled: "#f44336",
};

export function ExperimentPanel({ projectId }: ExperimentPanelProps) {
  const queryClient = useQueryClient();
  const [showForm, setShowForm] = useState(false);
  const [filter, setFilter] = useState<ExperimentStatus | "all">("all");
  const [formData, setFormData] = useState({
    name: "",
    category: "",
    model_a: "",
    model_b: "",
    traffic_split: 0.5,
    auto_promote: false,
  });

  const experimentsQuery = useQuery({
    queryKey: projectQueryKeys.experiments.all(projectId),
    queryFn: () => listExperiments(projectId),
  });

  const createMutation = useMutation({
    mutationFn: (data: typeof formData) =>
      createExperiment(projectId, data),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: projectQueryKeys.experiments.all(projectId),
      });
      setShowForm(false);
      setFormData({ name: "", category: "", model_a: "", model_b: "", traffic_split: 0.5, auto_promote: false });
    },
  });

  const startMutation = useMutation({
    mutationFn: (experimentId: string) => startExperiment(projectId, experimentId),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: projectQueryKeys.experiments.all(projectId),
      });
    },
  });

  const stopMutation = useMutation({
    mutationFn: (experimentId: string) => stopExperiment(projectId, experimentId),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: projectQueryKeys.experiments.all(projectId),
      });
    },
  });

  const autoPromoteMutation = useMutation({
    mutationFn: (experimentId: string) =>
      toggleExperimentAutoPromote(projectId, experimentId),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: projectQueryKeys.experiments.all(projectId),
      });
    },
  });

  const experiments = experimentsQuery.data?.experiments ?? [];
  const filtered = filter === "all" ? experiments : experiments.filter((e) => e.status === filter);

  const inputStyle: React.CSSProperties = {
    padding: "6px 10px",
    border: "1px solid #555",
    borderRadius: "6px",
    background: "#1a1a2e",
    color: "#e0e0e0",
    fontSize: "13px",
    width: "100%",
  };

  function renderMetricsComparison(exp: ABExperiment) {
    const m = exp.metrics;
    if (m.total_tasks === 0) {
      return <span style={{ color: "#666", fontSize: "12px" }}>No data yet</span>;
    }

    return (
      <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 1fr", gap: "8px", fontSize: "12px" }}>
        <div>
          <div style={{ color: "#999", marginBottom: "2px" }}>Quality</div>
          <div>A: {m.model_a_avg_quality.toFixed(3)}</div>
          <div>B: {m.model_b_avg_quality.toFixed(3)}</div>
        </div>
        <div>
          <div style={{ color: "#999", marginBottom: "2px" }}>Latency</div>
          <div>A: {m.model_a_avg_latency_ms.toFixed(0)}ms</div>
          <div>B: {m.model_b_avg_latency_ms.toFixed(0)}ms</div>
        </div>
        <div>
          <div style={{ color: "#999", marginBottom: "2px" }}>Cost</div>
          <div>A: ${m.model_a_avg_cost.toFixed(4)}</div>
          <div>B: ${m.model_b_avg_cost.toFixed(4)}</div>
        </div>
        {m.p_value != null && (
          <div style={{ gridColumn: "1 / -1", marginTop: "4px" }}>
            <span style={{ color: "#999" }}>p-value: </span>
            <span style={{ color: m.p_value < 0.05 ? "#4caf50" : "#ff9800" }}>
              {m.p_value.toFixed(4)}
            </span>
            {m.winner && (
              <span
                style={{
                  marginLeft: "8px",
                  padding: "2px 8px",
                  background: "#2a6b3a",
                  color: "#7effab",
                  borderRadius: "4px",
                  fontSize: "11px",
                }}
              >
                Winner: {m.winner}
              </span>
            )}
          </div>
        )}
      </div>
    );
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: "16px" }}>
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
        <h4 style={{ margin: 0, color: "#e0e0e0" }}>A/B Experiments</h4>
        <div style={{ display: "flex", gap: "8px", alignItems: "center" }}>
          <select
            value={filter}
            onChange={(e) => setFilter(e.target.value as ExperimentStatus | "all")}
            style={{
              padding: "4px 8px",
              background: "#1a1a2e",
              color: "#e0e0e0",
              border: "1px solid #555",
              borderRadius: "4px",
              fontSize: "12px",
            }}
          >
            <option value="all">All</option>
            <option value="draft">Draft</option>
            <option value="running">Running</option>
            <option value="completed">Completed</option>
            <option value="cancelled">Cancelled</option>
          </select>
          <button
            onClick={() => setShowForm(true)}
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
            + New Experiment
          </button>
        </div>
      </div>

      {showForm && (
        <div
          style={{
            background: "#1a1a2e",
            borderRadius: "8px",
            padding: "16px",
            border: "1px solid #444",
          }}
        >
          <h5 style={{ margin: "0 0 12px", color: "#e0e0e0" }}>Create Experiment</h5>
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "10px" }}>
            <input
              placeholder="Experiment name"
              value={formData.name}
              onChange={(e) => setFormData((d) => ({ ...d, name: e.target.value }))}
              style={inputStyle}
            />
            <input
              placeholder="Category (e.g. bug, feature)"
              value={formData.category}
              onChange={(e) => setFormData((d) => ({ ...d, category: e.target.value }))}
              style={inputStyle}
            />
            <input
              placeholder="Model A (control)"
              value={formData.model_a}
              onChange={(e) => setFormData((d) => ({ ...d, model_a: e.target.value }))}
              style={inputStyle}
            />
            <input
              placeholder="Model B (treatment)"
              value={formData.model_b}
              onChange={(e) => setFormData((d) => ({ ...d, model_b: e.target.value }))}
              style={inputStyle}
            />
            <div>
              <label style={{ color: "#999", fontSize: "12px" }}>
                Traffic to B: {(formData.traffic_split * 100).toFixed(0)}%
              </label>
              <input
                type="range"
                min="0"
                max="1"
                step="0.05"
                value={formData.traffic_split}
                onChange={(e) =>
                  setFormData((d) => ({ ...d, traffic_split: parseFloat(e.target.value) }))
                }
                style={{ width: "100%" }}
              />
            </div>
            <label style={{ display: "flex", alignItems: "center", gap: "8px", color: "#e0e0e0", fontSize: "13px" }}>
              <input
                type="checkbox"
                checked={formData.auto_promote}
                onChange={(e) => setFormData((d) => ({ ...d, auto_promote: e.target.checked }))}
              />
              Auto-promote winner
            </label>
          </div>
          <div style={{ marginTop: "12px", display: "flex", gap: "8px" }}>
            <button
              onClick={() => createMutation.mutate(formData)}
              disabled={createMutation.isPending || !formData.name || !formData.category || !formData.model_a || !formData.model_b}
              style={{
                padding: "6px 16px",
                background: "#2a6b3a",
                color: "#fff",
                border: "none",
                borderRadius: "6px",
                cursor: "pointer",
              }}
            >
              {createMutation.isPending ? "Creating..." : "Create"}
            </button>
            <button
              onClick={() => setShowForm(false)}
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

      {filtered.length === 0 ? (
        <div style={{ padding: "24px", textAlign: "center", color: "#666" }}>
          {experiments.length === 0
            ? "No experiments yet. Create one to compare models."
            : "No experiments match the selected filter."}
        </div>
      ) : (
        <div style={{ display: "flex", flexDirection: "column", gap: "12px" }}>
          {filtered.map((exp) => (
            <div
              key={exp.id}
              style={{
                background: "#1a1a2e",
                borderRadius: "8px",
                padding: "14px",
                border: "1px solid #333",
              }}
            >
              <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: "8px" }}>
                <div>
                  <span style={{ color: "#e0e0e0", fontWeight: 600 }}>{exp.name}</span>
                  <span
                    style={{
                      marginLeft: "8px",
                      padding: "2px 8px",
                      borderRadius: "4px",
                      fontSize: "11px",
                      background: statusColors[exp.status] + "22",
                      color: statusColors[exp.status],
                    }}
                  >
                    {exp.status}
                  </span>
                  <span style={{ marginLeft: "8px", color: "#888", fontSize: "12px" }}>
                    [{exp.category}]
                  </span>
                  {exp.auto_promote && (
                    <span style={{
                      marginLeft: "8px",
                      padding: "2px 8px",
                      borderRadius: "4px",
                      fontSize: "11px",
                      background: "#6b4a2a22",
                      color: "#ffb347",
                    }}>
                      auto-promote
                    </span>
                  )}
                </div>
                <div style={{ display: "flex", gap: "6px" }}>
                  {exp.status === "draft" && (
                    <button
                      onClick={() => startMutation.mutate(exp.id)}
                      disabled={startMutation.isPending}
                      style={{
                        padding: "3px 10px",
                        background: "#2a6b3a",
                        color: "#7effab",
                        border: "none",
                        borderRadius: "4px",
                        cursor: "pointer",
                        fontSize: "12px",
                      }}
                    >
                      Start
                    </button>
                  )}
                  {exp.status === "running" && (
                    <button
                      onClick={() => stopMutation.mutate(exp.id)}
                      disabled={stopMutation.isPending}
                      style={{
                        padding: "3px 10px",
                        background: "#6b2a2a",
                        color: "#ff6b6b",
                        border: "none",
                        borderRadius: "4px",
                        cursor: "pointer",
                        fontSize: "12px",
                      }}
                    >
                      Stop
                    </button>
                  )}
                  {(exp.status === "running" || exp.status === "draft") && (
                    <button
                      onClick={() => autoPromoteMutation.mutate(exp.id)}
                      disabled={autoPromoteMutation.isPending}
                      style={{
                        padding: "3px 10px",
                        background: exp.auto_promote ? "#6b4a2a" : "transparent",
                        color: exp.auto_promote ? "#ffb347" : "#999",
                        border: "1px solid #555",
                        borderRadius: "4px",
                        cursor: "pointer",
                        fontSize: "12px",
                      }}
                    >
                      {exp.auto_promote ? "Auto ✓" : "Auto"}
                    </button>
                  )}
                </div>
              </div>

              <div style={{ fontSize: "12px", color: "#aaa", marginBottom: "8px" }}>
                <span>A: {exp.model_a}</span>
                <span style={{ margin: "0 8px" }}>vs</span>
                <span>B: {exp.model_b}</span>
                <span style={{ marginLeft: "12px", color: "#888" }}>
                  ({(exp.traffic_split * 100).toFixed(0)}% to B)
                </span>
                <span style={{ marginLeft: "12px", color: "#888" }}>
                  {exp.metrics.total_tasks} tasks
                </span>
              </div>

              {renderMetricsComparison(exp)}
              {/* Progress bar */}
              {exp.status === "running" && (
                <div style={{ marginTop: "8px" }}>
                  <div style={{ display: "flex", justifyContent: "space-between", fontSize: "11px", color: "#888", marginBottom: "4px" }}>
                    <span>{exp.metrics.total_tasks}/60 samples ({Math.min((exp.metrics.total_tasks / 60) * 100, 100).toFixed(0)}%)</span>
                    {exp.metrics.total_tasks < 60 && (
                      <span>{60 - exp.metrics.total_tasks} remaining</span>
                    )}
                  </div>
                  <div style={{ height: "4px", background: "#333", borderRadius: "2px" }}>
                    <div
                      style={{
                        height: "100%",
                        width: `${Math.min((exp.metrics.total_tasks / 60) * 100, 100)}%`,
                        background: exp.metrics.total_tasks >= 60 ? "#4caf50" : "#7eb8ff",
                        borderRadius: "2px",
                        transition: "width 0.3s ease",
                      }}
                    />
                  </div>
                  {exp.metrics.p_value != null && (
                    <div style={{ marginTop: "4px", fontSize: "11px", color: "#888" }}>
                      Current p-value: <span style={{ color: exp.metrics.p_value < 0.05 ? "#4caf50" : "#ff9800" }}>{exp.metrics.p_value.toFixed(4)}</span>
                    </div>
                  )}
                </div>
              )}
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
