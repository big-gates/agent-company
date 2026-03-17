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
  const [orchEnabled, setOrchEnabled] = useState(true);

  useEffect(() => {
    if (project) {
      setName(project.name);
      setDescription(project.description ?? "");
      setAutonomyLevel((project.settings.autonomy_level ?? 0) as AutonomyLevel);
      setAutoApprove(project.settings.auto_approve_proposals);
      setCrossDeptSharing(project.settings.cross_department_sharing);
      setNotificationLevel(project.settings.notification_level);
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
    mutationFn: () =>
      updateProject(safeProjectId, {
        name: name.trim(),
        description: description.trim() || undefined,
        settings: {
          autonomy_level: autonomyLevel,
          auto_approve_proposals: autoApprove,
          cross_department_sharing: crossDeptSharing,
          notification_level: notificationLevel,
        } as never,
      }),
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
    </PageShell>
  );
}
