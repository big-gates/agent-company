import { useQuery, useMutation, useQueryClient } from "@tanstack/react-query";
import { useParams, Link } from "react-router-dom";
import { useState, useEffect } from "react";

import {
  getProject,
  updateProject,
  getOrchestratorConfig,
  updateOrchestratorConfig,
} from "@/shared/api/project-api";
import { projectQueryKeys } from "@/shared/api/project-query-keys";
import type {
  AgentType,
  AutonomyLevel,
  NotificationLevel,
  Project,
} from "@/shared/types/project-types";
import { PageShell } from "@/shared/ui/components/page-shell";
import { usePageTitle } from "@/shared/ui/hooks/use-page-title";

const AUTONOMY_LABELS: Record<AutonomyLevel, { label: string; description: string }> = {
  0: { label: "L0: Manual", description: "Every step requires human approval" },
  1: { label: "L1: Result-only", description: "Agents execute autonomously, humans approve final results" },
  2: { label: "L2: Threshold", description: "Auto-approve below cost/risk threshold" },
  3: { label: "L3: Auto + Review", description: "Full auto-execution with post-hoc review" },
  4: { label: "L4: Full Auto", description: "Fully autonomous, no human approval required" },
};

const NOTIFICATION_LEVELS: readonly { value: NotificationLevel; label: string }[] = [
  { value: "all", label: "All Events" },
  { value: "important", label: "Important Only" },
  { value: "critical", label: "Critical Only" },
  { value: "none", label: "None" },
] as const;

const AGENT_TYPE_OPTIONS: readonly AgentType[] = ["claude", "codex", "gemini"] as const;
const DEFAULT_ALLOWED_CATEGORIES = ["bug", "test", "docs"];
const DEFAULT_OPPORTUNITY_SCAN = {
  enabled: true,
  interval_sec: 300,
  include_runtime_events: true,
  include_shared_contexts: true,
  include_learning_insights: true,
} as const;

function AddRoutingRule({ onAdd }: { onAdd: (cat: string, model: string) => void }) {
  const [cat, setCat] = useState("");
  const [model, setModel] = useState("");
  return (
    <div style={{ display: "flex", gap: "8px", alignItems: "center", marginTop: "8px" }}>
      <input
        value={cat}
        onChange={(e) => setCat(e.target.value)}
        placeholder="Category (e.g. bug)"
        style={{
          width: "120px",
          background: "var(--ac-ref-color-slate900, #0f172a)",
          color: "inherit",
          border: "1px solid var(--ac-ref-color-slate700, #334155)",
          borderRadius: "6px",
          padding: "6px 10px",
          fontSize: "13px",
        }}
      />
      <input
        value={model}
        onChange={(e) => setModel(e.target.value)}
        placeholder="Model ID"
        style={{
          flex: 1,
          background: "var(--ac-ref-color-slate900, #0f172a)",
          color: "inherit",
          border: "1px solid var(--ac-ref-color-slate700, #334155)",
          borderRadius: "6px",
          padding: "6px 10px",
          fontSize: "13px",
        }}
      />
      <button
        type="button"
        onClick={() => { if (cat.trim() && model.trim()) { onAdd(cat.trim(), model.trim()); setCat(""); setModel(""); } }}
        className="button"
        style={{ padding: "6px 12px", fontSize: "13px" }}
      >
        Add
      </button>
    </div>
  );
}

export function ProjectSettingsPage() {
  const { projectId } = useParams<{ projectId: string }>();
  const safeProjectId = projectId ?? "";
  const queryClient = useQueryClient();

  usePageTitle("Project Settings");

  const projectQuery = useQuery({
    queryKey: projectQueryKeys.projects.detail(safeProjectId),
    queryFn: () => getProject(safeProjectId),
    enabled: safeProjectId.length > 0,
  });

  const orchestratorQuery = useQuery({
    queryKey: ["orchestrator-config", safeProjectId],
    queryFn: () => getOrchestratorConfig(safeProjectId),
    enabled: safeProjectId.length > 0,
  });

  const project = projectQuery.data;

  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [autonomyLevel, setAutonomyLevel] = useState<AutonomyLevel>(0);
  const [autoApprove, setAutoApprove] = useState(false);
  const [crossDeptSharing, setCrossDeptSharing] = useState(false);
  const [notificationLevel, setNotificationLevel] = useState<NotificationLevel>("all");
  const [orchAgentType, setOrchAgentType] = useState<AgentType>("claude");
  const [orchModelOverride, setOrchModelOverride] = useState("");
  const [riskThreshold, setRiskThreshold] = useState(0.6);
  const [maxAutoRisk, setMaxAutoRisk] = useState(0.3);
  const [allowedCategories, setAllowedCategories] = useState("bug,test,docs");
  const [orchEnabled, setOrchEnabled] = useState(true);
  const [modelRouting, setModelRouting] = useState<Record<string, { preferred_model: string; fallback_model?: string }>>({});
  const [scanEnabled, setScanEnabled] = useState(true);
  const [scanIntervalSec, setScanIntervalSec] = useState(300);
  const [includeRuntimeEvents, setIncludeRuntimeEvents] = useState(true);
  const [includeSharedContexts, setIncludeSharedContexts] = useState(true);
  const [includeLearningInsights, setIncludeLearningInsights] = useState(true);

  useEffect(() => {
    if (project) {
      setName(project.name);
      setDescription(project.description ?? "");
      setAutonomyLevel((project.settings.autonomy_level ?? 0) as AutonomyLevel);
      setAutoApprove(project.settings.auto_approve_proposals);
      setCrossDeptSharing(project.settings.cross_department_sharing);
      setNotificationLevel(project.settings.notification_level);
      setRiskThreshold(project.settings.risk_score_threshold ?? 0.6);
      setMaxAutoRisk(project.settings.auto_execution_policy?.max_auto_risk ?? 0.3);
      setAllowedCategories((project.settings.auto_execution_policy?.allowed_categories ?? DEFAULT_ALLOWED_CATEGORIES).join(","));
      setModelRouting(project.settings.model_routing ?? {});
      setOrchEnabled(project.settings.orchestrator?.enabled ?? true);
      setOrchAgentType((project.settings.orchestrator?.agent_type ?? "claude") as AgentType);
      setOrchModelOverride(project.settings.orchestrator?.model_override ?? "");
      setScanEnabled(project.settings.opportunity_scan?.enabled ?? DEFAULT_OPPORTUNITY_SCAN.enabled);
      setScanIntervalSec(project.settings.opportunity_scan?.interval_sec ?? DEFAULT_OPPORTUNITY_SCAN.interval_sec);
      setIncludeRuntimeEvents(project.settings.opportunity_scan?.include_runtime_events ?? DEFAULT_OPPORTUNITY_SCAN.include_runtime_events);
      setIncludeSharedContexts(project.settings.opportunity_scan?.include_shared_contexts ?? DEFAULT_OPPORTUNITY_SCAN.include_shared_contexts);
      setIncludeLearningInsights(project.settings.opportunity_scan?.include_learning_insights ?? DEFAULT_OPPORTUNITY_SCAN.include_learning_insights);
    }
  }, [project]);

  useEffect(() => {
    if (orchestratorQuery.data) {
      setOrchAgentType((orchestratorQuery.data.agent_type ?? "claude") as AgentType);
      setOrchModelOverride(orchestratorQuery.data.model_override ?? "");
      setOrchEnabled(orchestratorQuery.data.enabled ?? true);
    }
  }, [orchestratorQuery.data]);

  const updateProjectMutation = useMutation({
    mutationFn: () => {
      const allowedCategoryList = allowedCategories
        .split(",")
        .map((value) => value.trim())
        .filter(Boolean);
      const settings = {
        ...(project?.settings ?? {}),
        orchestrator: {
          ...(project?.settings.orchestrator ?? {}),
          enabled: orchEnabled,
          agent_type: orchAgentType,
          model_override: orchModelOverride.trim() || null,
        },
        autonomy_level: autonomyLevel,
        auto_approve_proposals: autoApprove,
        cross_department_sharing: crossDeptSharing,
        notification_level: notificationLevel,
        risk_score_threshold: riskThreshold,
        model_routing: modelRouting,
        auto_execution_policy: {
          ...(project?.settings.auto_execution_policy ?? {}),
          max_auto_risk: maxAutoRisk,
          allowed_categories:
            allowedCategoryList.length > 0 ? allowedCategoryList : DEFAULT_ALLOWED_CATEGORIES,
        },
        opportunity_scan: {
          ...(project?.settings.opportunity_scan ?? DEFAULT_OPPORTUNITY_SCAN),
          enabled: scanEnabled,
          interval_sec: Math.max(30, Math.round(scanIntervalSec)),
          include_runtime_events: includeRuntimeEvents,
          include_shared_contexts: includeSharedContexts,
          include_learning_insights: includeLearningInsights,
        },
      };

      return updateProject(safeProjectId, {
        name: name.trim(),
        description: description.trim() || undefined,
        settings,
      });
    },
    onSuccess: () => {
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.projects.detail(safeProjectId),
      });
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.dashboard.summary(safeProjectId),
      });
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.projects.all,
      });
    },
  });

  const updateOrchMutation = useMutation({
    mutationFn: () =>
      updateOrchestratorConfig(safeProjectId, {
        enabled: orchEnabled,
        agent_type: orchAgentType,
        model_override: orchModelOverride.trim() || undefined,
      }),
    onSuccess: () => {
      void queryClient.invalidateQueries({
        queryKey: ["orchestrator-config", safeProjectId],
      });
    },
  });

  if (!safeProjectId) {
    return (
      <PageShell title="Settings">
        <p>Invalid project ID.</p>
      </PageShell>
    );
  }

  if (projectQuery.isPending) {
    return (
      <PageShell title="Settings">
        <p>Loading settings...</p>
      </PageShell>
    );
  }

  return (
    <PageShell
      title="Project Settings"
      actions={
        <Link
          to={`/projects/${encodeURIComponent(safeProjectId)}`}
          className="button secondary"
          style={{ textDecoration: "none" }}
        >
          Back to Project
        </Link>
      }
    >
      {/* Project Info */}
      <section className="section-card" style={{ marginBottom: "16px" }}>
        <h3 style={{ margin: "0 0 16px 0" }}>General</h3>
        <div className="settings-form-grid">
          <div className="form-field">
            <label htmlFor="settings-name">Project Name</label>
            <input
              id="settings-name"
              value={name}
              onChange={(e) => setName(e.target.value)}
              style={{
                background: "var(--ac-ref-color-slate900, #0f172a)",
                color: "inherit",
                border: "1px solid var(--ac-ref-color-slate700, #334155)",
                borderRadius: "6px",
                padding: "8px 12px",
                fontSize: "14px",
              }}
            />
          </div>
          <div className="form-field" style={{ gridColumn: "1 / -1" }}>
            <label htmlFor="settings-desc">Description</label>
            <textarea
              id="settings-desc"
              value={description}
              onChange={(e) => setDescription(e.target.value)}
              rows={3}
              style={{
                background: "var(--ac-ref-color-slate900, #0f172a)",
                color: "inherit",
                border: "1px solid var(--ac-ref-color-slate700, #334155)",
                borderRadius: "6px",
                padding: "8px 12px",
                fontSize: "14px",
                resize: "vertical",
              }}
            />
          </div>
        </div>
      </section>

      {/* Autonomy Level */}
      <section className="section-card" style={{ marginBottom: "16px" }}>
        <h3 style={{ margin: "0 0 16px 0" }}>Autonomy Level</h3>
        <div style={{ display: "flex", flexDirection: "column", gap: "8px" }}>
          {([0, 1, 2, 3, 4] as const).map((level) => (
            <label
              key={level}
              style={{
                display: "flex",
                alignItems: "flex-start",
                gap: "10px",
                padding: "10px 14px",
                borderRadius: "8px",
                cursor: "pointer",
                background:
                  autonomyLevel === level
                    ? "rgba(129, 140, 248, 0.12)"
                    : "transparent",
                border:
                  autonomyLevel === level
                    ? "1px solid rgba(129, 140, 248, 0.3)"
                    : "1px solid transparent",
              }}
            >
              <input
                type="radio"
                name="autonomy"
                value={level}
                checked={autonomyLevel === level}
                onChange={() => setAutonomyLevel(level)}
                style={{ marginTop: "3px" }}
              />
              <div>
                <strong style={{ fontSize: "0.875rem" }}>
                  {AUTONOMY_LABELS[level].label}
                </strong>
                <p
                  style={{
                    margin: "2px 0 0 0",
                    fontSize: "0.8125rem",
                    color: "var(--ac-ref-color-slate400, #94a3b8)",
                  }}
                >
                  {AUTONOMY_LABELS[level].description}
                </p>
              </div>
            </label>
          ))}
        </div>
      </section>

      {/* Approval & Sharing */}
      <section className="section-card" style={{ marginBottom: "16px" }}>
        <h3 style={{ margin: "0 0 16px 0" }}>Policies</h3>
        <div style={{ display: "flex", flexDirection: "column", gap: "12px" }}>
          <label style={{ display: "flex", alignItems: "center", gap: "10px", cursor: "pointer" }}>
            <input
              type="checkbox"
              checked={autoApprove}
              onChange={(e) => setAutoApprove(e.target.checked)}
            />
            <div>
              <strong style={{ fontSize: "0.875rem" }}>Auto-approve proposals</strong>
              <p
                style={{
                  margin: "2px 0 0 0",
                  fontSize: "0.8125rem",
                  color: "var(--ac-ref-color-slate400, #94a3b8)",
                }}
              >
                Automatically approve proposals based on autonomy level
              </p>
            </div>
          </label>

          <label style={{ display: "flex", alignItems: "center", gap: "10px", cursor: "pointer" }}>
            <input
              type="checkbox"
              checked={crossDeptSharing}
              onChange={(e) => setCrossDeptSharing(e.target.checked)}
            />
            <div>
              <strong style={{ fontSize: "0.875rem" }}>Cross-department sharing</strong>
              <p
                style={{
                  margin: "2px 0 0 0",
                  fontSize: "0.8125rem",
                  color: "var(--ac-ref-color-slate400, #94a3b8)",
                }}
              >
                Allow departments to share contexts automatically
              </p>
            </div>
          </label>

          <div className="form-field" style={{ marginTop: "4px" }}>
            <label htmlFor="notification-level">Notification Level</label>
            <select
              id="notification-level"
              value={notificationLevel}
              onChange={(e) => setNotificationLevel(e.target.value as NotificationLevel)}
              style={{
                background: "var(--ac-ref-color-slate900, #0f172a)",
                color: "inherit",
                border: "1px solid var(--ac-ref-color-slate700, #334155)",
                borderRadius: "6px",
                padding: "8px 12px",
                fontSize: "14px",
                maxWidth: "300px",
              }}
            >
              {NOTIFICATION_LEVELS.map((n) => (
                <option key={n.value} value={n.value}>
                  {n.label}
                </option>
              ))}
            </select>
          </div>

          <div className="form-field" style={{ marginTop: "4px" }}>
            <label htmlFor="risk-threshold">Risk Score Threshold</label>
            <div style={{ display: "flex", alignItems: "center", gap: "12px" }}>
              <input
                id="risk-threshold"
                type="range"
                min="0"
                max="1"
                step="0.05"
                value={riskThreshold}
                onChange={(e) => setRiskThreshold(Number(e.target.value))}
                style={{ flex: 1, maxWidth: "300px" }}
              />
              <span style={{ fontSize: "14px", fontFamily: "monospace", minWidth: "40px" }}>
                {riskThreshold.toFixed(2)}
              </span>
            </div>
            <p style={{ margin: "4px 0 0 0", fontSize: "0.8125rem", color: "var(--ac-ref-color-slate400, #94a3b8)" }}>
              Proposals with risk above this threshold require manual review
            </p>
          </div>
        </div>
      </section>

      {/* Auto Execution Policy */}
      <section className="section-card" style={{ marginBottom: "16px" }}>
        <h3 style={{ margin: "0 0 16px 0" }}>Auto Execution Policy</h3>
        <p style={{ fontSize: "0.8125rem", color: "var(--ac-ref-color-slate400, #94a3b8)", marginBottom: "12px" }}>
          Controls which tasks can run automatically (requires Autonomy L3+)
        </p>
        <div className="form-field" style={{ marginBottom: "12px" }}>
          <label htmlFor="max-auto-risk">Max Auto-Execution Risk</label>
          <div style={{ display: "flex", alignItems: "center", gap: "12px" }}>
            <input
              id="max-auto-risk"
              type="range"
              min="0"
              max="1"
              step="0.05"
              value={maxAutoRisk}
              onChange={(e) => setMaxAutoRisk(Number(e.target.value))}
              style={{ flex: 1, maxWidth: "300px" }}
            />
            <span style={{ fontSize: "14px", fontFamily: "monospace", minWidth: "40px" }}>
              {maxAutoRisk.toFixed(2)}
            </span>
          </div>
        </div>
        <div className="form-field">
          <label htmlFor="allowed-categories">Allowed Categories</label>
          <input
            id="allowed-categories"
            value={allowedCategories}
            onChange={(e) => setAllowedCategories(e.target.value)}
            placeholder="bug,test,docs"
            style={{
              background: "var(--ac-ref-color-slate900, #0f172a)",
              color: "inherit",
              border: "1px solid var(--ac-ref-color-slate700, #334155)",
              borderRadius: "6px",
              padding: "8px 12px",
              fontSize: "14px",
              maxWidth: "400px",
            }}
          />
          <p style={{ margin: "4px 0 0 0", fontSize: "0.8125rem", color: "var(--ac-ref-color-slate400, #94a3b8)" }}>
            Comma-separated list of task categories that can auto-execute
          </p>
        </div>
      </section>

      <section className="section-card" style={{ marginBottom: "16px" }}>
        <h3 style={{ margin: "0 0 16px 0" }}>Development Opportunity Scan</h3>
        <div style={{ display: "flex", flexDirection: "column", gap: "12px" }}>
          <label style={{ display: "flex", alignItems: "center", gap: "10px", cursor: "pointer" }}>
            <input
              type="checkbox"
              checked={scanEnabled}
              onChange={(e) => setScanEnabled(e.target.checked)}
            />
            <div>
              <strong style={{ fontSize: "0.875rem" }}>Enable background scans</strong>
              <p
                style={{
                  margin: "2px 0 0 0",
                  fontSize: "0.8125rem",
                  color: "var(--ac-ref-color-slate400, #94a3b8)",
                }}
              >
                Periodically detect development opportunities and surface them for review
              </p>
            </div>
          </label>

          <div className="form-field" style={{ marginTop: "4px" }}>
            <label htmlFor="opportunity-scan-interval">Scan Interval (seconds)</label>
            <input
              id="opportunity-scan-interval"
              type="number"
              min={30}
              step={30}
              value={scanIntervalSec}
              onChange={(e) => setScanIntervalSec(Number(e.target.value) || DEFAULT_OPPORTUNITY_SCAN.interval_sec)}
              style={{
                background: "var(--ac-ref-color-slate900, #0f172a)",
                color: "inherit",
                border: "1px solid var(--ac-ref-color-slate700, #334155)",
                borderRadius: "6px",
                padding: "8px 12px",
                fontSize: "14px",
                maxWidth: "180px",
              }}
            />
            <p style={{ margin: "4px 0 0 0", fontSize: "0.8125rem", color: "var(--ac-ref-color-slate400, #94a3b8)" }}>
              Minimum 30 seconds. Recommended: 300 seconds for steady monitoring.
            </p>
          </div>

          <label style={{ display: "flex", alignItems: "center", gap: "10px", cursor: "pointer" }}>
            <input
              type="checkbox"
              checked={includeRuntimeEvents}
              onChange={(e) => setIncludeRuntimeEvents(e.target.checked)}
            />
            <div>
              <strong style={{ fontSize: "0.875rem" }}>Include runtime events</strong>
              <p
                style={{
                  margin: "2px 0 0 0",
                  fontSize: "0.8125rem",
                  color: "var(--ac-ref-color-slate400, #94a3b8)",
                }}
              >
                Use task failures, retries, stale queues, and workload pressure as scan signals
              </p>
            </div>
          </label>

          <label style={{ display: "flex", alignItems: "center", gap: "10px", cursor: "pointer" }}>
            <input
              type="checkbox"
              checked={includeSharedContexts}
              onChange={(e) => setIncludeSharedContexts(e.target.checked)}
            />
            <div>
              <strong style={{ fontSize: "0.875rem" }}>Include shared contexts</strong>
              <p
                style={{
                  margin: "2px 0 0 0",
                  fontSize: "0.8125rem",
                  color: "var(--ac-ref-color-slate400, #94a3b8)",
                }}
              >
                Detect cross-department follow-up work from unconsumed context handoffs
              </p>
            </div>
          </label>

          <label style={{ display: "flex", alignItems: "center", gap: "10px", cursor: "pointer" }}>
            <input
              type="checkbox"
              checked={includeLearningInsights}
              onChange={(e) => setIncludeLearningInsights(e.target.checked)}
            />
            <div>
              <strong style={{ fontSize: "0.875rem" }}>Include learning insights</strong>
              <p
                style={{
                  margin: "2px 0 0 0",
                  fontSize: "0.8125rem",
                  color: "var(--ac-ref-color-slate400, #94a3b8)",
                }}
              >
                Feed recent failure patterns and hotspots into proposal detection
              </p>
            </div>
          </label>
        </div>
      </section>

      {/* Save Project */}
      <div style={{ marginBottom: "16px" }}>
        <button
          className="button"
          onClick={() => updateProjectMutation.mutate()}
          disabled={updateProjectMutation.isPending || !name.trim()}
        >
          {updateProjectMutation.isPending ? "Saving..." : "Save Project Settings"}
        </button>
        {updateProjectMutation.isSuccess ? (
          <span style={{ marginLeft: "12px", color: "#4caf50", fontSize: "0.875rem" }}>
            Saved
          </span>
        ) : null}
        {updateProjectMutation.isError ? (
          <span style={{ marginLeft: "12px", color: "#f44336", fontSize: "0.875rem" }}>
            Failed to save
          </span>
        ) : null}
      </div>

      {/* Orchestrator Config */}
      <section className="section-card" style={{ marginBottom: "16px" }}>
        <h3 style={{ margin: "0 0 16px 0" }}>Orchestrator</h3>
        <div className="settings-form-grid">
          <label style={{ display: "flex", alignItems: "center", gap: "10px", gridColumn: "1 / -1", cursor: "pointer" }}>
            <input
              type="checkbox"
              checked={orchEnabled}
              onChange={(e) => setOrchEnabled(e.target.checked)}
            />
            <strong style={{ fontSize: "0.875rem" }}>Orchestrator Enabled</strong>
          </label>

          <div className="form-field">
            <label htmlFor="orch-agent-type">Agent Type</label>
            <select
              id="orch-agent-type"
              value={orchAgentType}
              onChange={(e) => setOrchAgentType(e.target.value as AgentType)}
              style={{
                background: "var(--ac-ref-color-slate900, #0f172a)",
                color: "inherit",
                border: "1px solid var(--ac-ref-color-slate700, #334155)",
                borderRadius: "6px",
                padding: "8px 12px",
                fontSize: "14px",
              }}
            >
              {AGENT_TYPE_OPTIONS.map((t) => (
                <option key={t} value={t}>
                  {t}
                </option>
              ))}
            </select>
          </div>

          <div className="form-field">
            <label htmlFor="orch-model">Model Override</label>
            <input
              id="orch-model"
              placeholder="e.g. claude-opus-4-6"
              value={orchModelOverride}
              onChange={(e) => setOrchModelOverride(e.target.value)}
              style={{
                background: "var(--ac-ref-color-slate900, #0f172a)",
                color: "inherit",
                border: "1px solid var(--ac-ref-color-slate700, #334155)",
                borderRadius: "6px",
                padding: "8px 12px",
                fontSize: "14px",
              }}
            />
          </div>
        </div>

        <button
          className="button"
          onClick={() => updateOrchMutation.mutate()}
          disabled={updateOrchMutation.isPending}
          style={{ marginTop: "12px" }}
        >
          {updateOrchMutation.isPending ? "Saving..." : "Save Orchestrator"}
        </button>
        {updateOrchMutation.isSuccess ? (
          <span style={{ marginLeft: "12px", color: "#4caf50", fontSize: "0.875rem" }}>
            Saved
          </span>
        ) : null}
      </section>

      {/* Model Routing */}
      <section className="section-card" style={{ marginBottom: "16px" }}>
        <h3 style={{ margin: "0 0 16px 0" }}>Model Routing</h3>
        <p style={{ fontSize: "0.8125rem", color: "var(--ac-ref-color-slate400, #94a3b8)", marginBottom: "12px" }}>
          Route tasks to different models based on category
        </p>
        {Object.entries(modelRouting).map(([cat, rule]) => (
          <div key={cat} style={{ display: "flex", gap: "8px", alignItems: "center", marginBottom: "8px" }}>
            <span style={{ minWidth: "100px", fontSize: "14px" }}>{cat}</span>
            <input
              value={rule.preferred_model}
              onChange={(e) => setModelRouting(prev => ({
                ...prev,
                [cat]: { ...prev[cat], preferred_model: e.target.value },
              }))}
              placeholder="Model ID"
              style={{
                flex: 1,
                background: "var(--ac-ref-color-slate900, #0f172a)",
                color: "inherit",
                border: "1px solid var(--ac-ref-color-slate700, #334155)",
                borderRadius: "6px",
                padding: "6px 10px",
                fontSize: "13px",
              }}
            />
            <button
              type="button"
              onClick={() => setModelRouting(prev => {
                const next = { ...prev };
                delete next[cat];
                return next;
              })}
              style={{
                background: "transparent",
                border: "1px solid rgba(244,67,54,0.3)",
                color: "#f44336",
                borderRadius: "6px",
                padding: "4px 8px",
                cursor: "pointer",
                fontSize: "12px",
              }}
            >
              Remove
            </button>
          </div>
        ))}
        <AddRoutingRule onAdd={(cat, model) => setModelRouting(prev => ({
          ...prev,
          [cat]: { preferred_model: model },
        }))} />
      </section>
    </PageShell>
  );
}
