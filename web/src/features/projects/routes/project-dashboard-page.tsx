import { useQuery, useMutation, useQueryClient } from "@tanstack/react-query";
import { useParams, Link } from "react-router-dom";
import { useState, useCallback, useEffect } from "react";

import {
  getDashboardSummary,
  listProposals,
  createDepartment,
  deleteDepartment,
  updateAgent,
  startProjectExecution,
  getExecutionStatus,
} from "@/shared/api/project-api";
import { projectQueryKeys } from "@/shared/api/project-query-keys";
import type {
  AgentOverview,
  AgentType,
  CreateDepartmentRequest,
  DepartmentCategory,
  DepartmentOverview,
  WsEvent,
} from "@/shared/types/project-types";
import { PageShell } from "@/shared/ui/components/page-shell";
import { PathAutocomplete } from "@/shared/ui/components/path-autocomplete";
import { usePageTitle } from "@/shared/ui/hooks/use-page-title";
import { useProjectWebSocket } from "@/shared/ui/hooks/use-project-websocket";
import { useExecutionStore } from "../store/execution-store";
import { ChatOverlay } from "../ui/chat-overlay";

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

const PRESET_CATEGORIES: readonly {
  value: DepartmentCategory;
  label: string;
}[] = [
  { value: "backend", label: "Backend" },
  { value: "frontend", label: "Frontend" },
  { value: "mobile", label: "Mobile (Android/iOS)" },
  { value: "ml", label: "ML / AI" },
  { value: "devops", label: "DevOps / Infra" },
  { value: "qa", label: "QA / Testing" },
  { value: "design", label: "Design" },
  { value: "finance", label: "Finance" },
  { value: "business", label: "Business" },
  { value: "marketing", label: "Marketing" },
  { value: "legal", label: "Legal" },
  { value: "hr", label: "HR" },
] as const;

const AGENT_TYPE_OPTIONS: readonly AgentType[] = [
  "claude",
  "codex",
  "gemini",
] as const;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

function formatCategory(category: DepartmentCategory): string {
  if (typeof category === "string") {
    return category;
  }
  return category.custom;
}

const STATUS_COLORS: Record<AgentOverview["status"], string> = {
  idle: "#9e9e9e",
  working: "#4caf50",
  error: "#f44336",
};

const STALE_THRESHOLD_MS = 30_000;

function formatElapsed(ms: number): string {
  const totalSec = Math.floor(ms / 1000);
  const min = Math.floor(totalSec / 60);
  const sec = totalSec % 60;
  return min > 0 ? `${String(min)}m ${String(sec)}s` : `${String(sec)}s`;
}

function useNowTick(enabled: boolean, intervalMs = 1000): number {
  const [now, setNow] = useState(Date.now);
  useEffect(() => {
    if (!enabled) return;
    const id = setInterval(() => setNow(Date.now()), intervalMs);
    return () => clearInterval(id);
  }, [enabled, intervalMs]);
  return now;
}

// ---------------------------------------------------------------------------
// Sub-components
// ---------------------------------------------------------------------------

function AgentDot({ agent }: { agent: AgentOverview }) {
  return (
    <span
      title={`${agent.name} (${agent.agent_type}) - ${agent.status}${agent.current_task ? `: ${agent.current_task}` : ""}`}
      style={{
        display: "inline-block",
        width: "10px",
        height: "10px",
        borderRadius: "50%",
        backgroundColor: STATUS_COLORS[agent.status],
        marginRight: "4px",
      }}
    />
  );
}

function DeptRunningInfo({
  runningTaskCount,
  runningTaskInfos,
}: {
  runningTaskCount: number;
  runningTaskInfos: RunningTaskInfo[];
}) {
  const now = useNowTick(runningTaskCount > 0);
  const primary = runningTaskInfos[0];
  const elapsed = primary?.startedAt ? now - primary.startedAt : 0;
  const isStale = primary?.lastActivityAt ? now - primary.lastActivityAt > STALE_THRESHOLD_MS : false;
  const activityMsg = primary?.lastActivityMessage || null;

  return (
    <div className={`dept-card-running${isStale ? " stale" : ""}`}>
      <span className={`running-dot${isStale ? " stale" : ""}`} />
      <div className="dept-card-running-details">
        <span className="dept-card-running-summary">
          {String(runningTaskCount)} task{runningTaskCount !== 1 ? "s" : ""} running
          {primary && elapsed > 0 ? ` · ${formatElapsed(elapsed)}` : ""}
        </span>
        {activityMsg ? (
          <span className="dept-card-activity-msg">{activityMsg}</span>
        ) : isStale ? (
          <span className="dept-card-activity-msg stale">응답을 기다리고 있어요…</span>
        ) : null}
      </div>
    </div>
  );
}

interface RunningTaskInfo {
  taskId: string;
  title: string;
  startedAt: number;
  lastActivityAt: number;
  lastActivityMessage: string;
}

function DepartmentCard({
  projectId,
  department,
  onDelete,
  isDeleting,
  runningTaskCount,
  runningTaskInfos,
  isSelected,
  onToggleTarget,
}: {
  projectId: string;
  department: DepartmentOverview;
  onDelete: () => void;
  isDeleting: boolean;
  runningTaskCount: number;
  runningTaskInfos: RunningTaskInfo[];
  isSelected: boolean;
  onToggleTarget: (deptId: string) => void;
}) {
  const queryClient = useQueryClient();
  const [isAgentMenuOpen, setAgentMenuOpen] = useState(false);
  const workingAgents = department.agents.filter(
    (a) => a.status === "working",
  );
  const currentAgent = department.agents[0] ?? null;
  const currentTask =
    workingAgents.length > 0 ? workingAgents[0]?.current_task : null;
  const deptLink = `/projects/${encodeURIComponent(projectId)}/departments/${encodeURIComponent(department.id)}`;

  const updateAgentMutation = useMutation({
    mutationFn: (agentType: AgentType) => {
      if (!currentAgent) {
        throw new Error("No agent assigned to this department.");
      }

      return updateAgent(projectId, department.id, currentAgent.id, {
        agent_type: agentType,
      });
    },
    onSuccess: () => {
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.dashboard.summary(projectId),
      });
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.departments.detail(projectId, department.id),
      });
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.agents.all(projectId, department.id),
      });
      setAgentMenuOpen(false);
    },
  });

  function handleCardKeyDown(event: React.KeyboardEvent<HTMLElement>) {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      onToggleTarget(department.id);
    }
  }

  return (
    <article className={`section-card dept-card${isSelected ? " selected" : ""}`}>
      <div
        className="dept-card-hitbox"
        onClick={() => onToggleTarget(department.id)}
        onKeyDown={handleCardKeyDown}
        role="button"
        tabIndex={0}
        aria-pressed={isSelected}
      >
        <div className="dept-card-header">
          <h3 style={{ margin: 0 }}>{department.name}</h3>
          <div className="dept-card-header-meta">
            {isSelected ? (
              <span className="dept-card-targeted">Targeted</span>
            ) : null}
            <span className="dept-card-category">
              {formatCategory(department.category)}
            </span>
          </div>
        </div>

        <div style={{ marginBottom: "8px" }}>
          {currentAgent ? (
            <div className="dept-card-agent-block">
              <span className="dept-card-agent-label">Current agent</span>
              <button
                type="button"
                className="dept-card-agent-button"
                aria-expanded={isAgentMenuOpen}
                onClick={(event) => {
                  event.stopPropagation();
                  setAgentMenuOpen((prev) => !prev);
                }}
              >
                <span className="dept-card-agent-main">
                  <AgentDot agent={currentAgent} />
                  <span className="dept-card-agent-name">
                    {currentAgent.name}
                  </span>
                </span>
                <span className="dept-card-agent-provider">
                  {currentAgent.agent_type}
                </span>
              </button>

              {isAgentMenuOpen ? (
                <div
                  className="dept-card-agent-menu"
                  onClick={(event) => event.stopPropagation()}
                >
                  {AGENT_TYPE_OPTIONS.map((agentType) => {
                    const isActive = agentType === currentAgent.agent_type;
                    return (
                      <button
                        key={agentType}
                        type="button"
                        className={`dept-card-agent-option${isActive ? " active" : ""}`}
                        disabled={updateAgentMutation.isPending}
                        onClick={(event) => {
                          event.stopPropagation();

                          if (isActive) {
                            setAgentMenuOpen(false);
                            return;
                          }

                          updateAgentMutation.mutate(agentType);
                        }}
                      >
                        {agentType}
                      </button>
                    );
                  })}
                  {updateAgentMutation.isError ? (
                    <p className="dept-card-agent-error">
                      {updateAgentMutation.error instanceof Error
                        ? updateAgentMutation.error.message
                        : "Failed to change agent."}
                    </p>
                  ) : null}
                </div>
              ) : null}
            </div>
          ) : (
            <span className="dept-card-empty">No agents</span>
          )}
        </div>

        {currentTask ? (
          <p className="dept-card-task">Current: {currentTask}</p>
        ) : null}

        {runningTaskCount > 0 ? (
          <DeptRunningInfo
            runningTaskCount={runningTaskCount}
            runningTaskInfos={runningTaskInfos}
          />
        ) : null}
      </div>
      <div className="dept-card-footer">
        <Link
          to={deptLink}
          className="button secondary small"
          style={{ textDecoration: "none" }}
        >
          Setting
        </Link>
        <button
          type="button"
          className="button danger small"
          onClick={onDelete}
          disabled={isDeleting}
        >
          {isDeleting ? "Deleting..." : "Delete"}
        </button>
      </div>
    </article>
  );
}

// ---------------------------------------------------------------------------
// Add Department Form
// ---------------------------------------------------------------------------

interface AddDepartmentFormProps {
  projectId: string;
  onClose: () => void;
}

function AddDepartmentForm({ projectId, onClose }: AddDepartmentFormProps) {
  const queryClient = useQueryClient();
  const [name, setName] = useState("");
  const [selectedCategory, setSelectedCategory] = useState("backend");
  const [customCategory, setCustomCategory] = useState("");
  const [workdir, setWorkdir] = useState("");
  const [description, setDescription] = useState("");

  const isCustom = selectedCategory === "__custom__";

  const mutation = useMutation({
    mutationFn: (data: CreateDepartmentRequest) =>
      createDepartment(projectId, data),
    onSuccess: () => {
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.dashboard.summary(projectId),
      });
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.departments.all(projectId),
      });
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.projects.all,
      });
      onClose();
    },
  });

  function handleSubmit(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();

    const trimmedName = name.trim();
    const trimmedWorkdir = workdir.trim();
    if (!trimmedName || !trimmedWorkdir) return;

    const category: DepartmentCategory = isCustom
      ? { custom: customCategory.trim() || "custom" }
      : (selectedCategory as DepartmentCategory);

    mutation.mutate({
      name: trimmedName,
      category,
      workdir: trimmedWorkdir,
      description: description.trim() || undefined,
    });
  }

  return (
    <form onSubmit={handleSubmit} className="add-dept-form section-card">
      <h4 style={{ margin: "0 0 12px 0" }}>Add Department</h4>

      <div className="add-dept-grid">
        <div className="form-field">
          <label htmlFor="dept-name">Name</label>
          <input
            id="dept-name"
            placeholder="e.g. Backend Team"
            value={name}
            onChange={(e) => setName(e.target.value)}
            required
          />
        </div>

        <div className="form-field">
          <label htmlFor="dept-category">Category</label>
          <select
            id="dept-category"
            value={selectedCategory}
            onChange={(e) => setSelectedCategory(e.target.value)}
          >
            {PRESET_CATEGORIES.map((c) => (
              <option
                key={typeof c.value === "string" ? c.value : "custom"}
                value={typeof c.value === "string" ? c.value : "__custom__"}
              >
                {c.label}
              </option>
            ))}
            <option value="__custom__">Custom...</option>
          </select>
        </div>

        {isCustom && (
          <div className="form-field">
            <label htmlFor="dept-custom-cat">Custom Category</label>
            <input
              id="dept-custom-cat"
              placeholder="e.g. accounting"
              value={customCategory}
              onChange={(e) => setCustomCategory(e.target.value)}
              required
            />
          </div>
        )}

        <div className="form-field" style={{ gridColumn: "1 / -1" }}>
          <label htmlFor="dept-workdir">Working Directory</label>
          <PathAutocomplete
            id="dept-workdir"
            placeholder="/Users/you/project-backend"
            value={workdir}
            onChange={setWorkdir}
            required
          />
          <span className="form-hint">
            Type a path to see directory suggestions from your filesystem
          </span>
        </div>

        <div className="form-field" style={{ gridColumn: "1 / -1" }}>
          <label htmlFor="dept-desc">Description (optional)</label>
          <input
            id="dept-desc"
            placeholder="Brief description of the department"
            value={description}
            onChange={(e) => setDescription(e.target.value)}
          />
        </div>
      </div>

      <div style={{ display: "flex", gap: "8px", marginTop: "12px" }}>
        <button
          className="button"
          type="submit"
          disabled={!name.trim() || !workdir.trim() || mutation.isPending}
        >
          {mutation.isPending ? "Creating..." : "Create Department"}
        </button>
        <button
          className="button secondary"
          type="button"
          onClick={onClose}
        >
          Cancel
        </button>
      </div>

      {mutation.isError && (
        <p style={{ color: "var(--md-sys-color-error, red)", marginTop: "8px" }}>
          {mutation.error instanceof Error
            ? mutation.error.message
            : "Failed to create department"}
        </p>
      )}
    </form>
  );
}

// ---------------------------------------------------------------------------
// Page
// ---------------------------------------------------------------------------

export function ProjectDashboardPage() {
  const { projectId } = useParams<{ projectId: string }>();
  const safeProjectId = projectId ?? "";
  const [showAddDept, setShowAddDept] = useState(false);
  const [chatOpen, setChatOpen] = useState(true);
  const [selectedDeptIds, setSelectedDeptIds] = useState<string[]>([]);
  const queryClient = useQueryClient();

  usePageTitle("Project Dashboard");

  const deleteDeptMutation = useMutation({
    mutationFn: (deptId: string) => deleteDepartment(safeProjectId, deptId),
    onSuccess: () => {
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.dashboard.summary(safeProjectId),
      });
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.departments.all(safeProjectId),
      });
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.projects.all,
      });
    },
  });

  function handleDeleteDept(dept: DepartmentOverview) {
    if (!window.confirm(`Delete department "${dept.name}"? All agents and tasks in it will be lost.`)) {
      return;
    }
    deleteDeptMutation.mutate(dept.id);
  }

  const executionStore = useExecutionStore();

  const handleWsEvent = useCallback(
    (event: WsEvent) => {
      executionStore.handleWsEvent(event);
      if (
        event.type === "task:completed" ||
        event.type === "task:failed"
      ) {
        void queryClient.invalidateQueries({
          queryKey: projectQueryKeys.dashboard.summary(safeProjectId),
        });
      }
    },
    [executionStore, queryClient, safeProjectId],
  );

  useProjectWebSocket(safeProjectId, { onEvent: handleWsEvent });

  const startMutation = useMutation({
    mutationFn: () => startProjectExecution(safeProjectId),
    onSuccess: () => {
      executionStore.setRunning(true);
    },
  });

  // Sync execution status on mount (persists across refreshes)
  useQuery({
    queryKey: ["projects", safeProjectId, "execution", "status"],
    queryFn: async () => {
      const status = await getExecutionStatus(safeProjectId);
      executionStore.setRunning(status.running);
      return status;
    },
    enabled: safeProjectId.length > 0,
    refetchInterval: 15_000,
  });

  const dashboardQuery = useQuery({
    queryKey: projectQueryKeys.dashboard.summary(safeProjectId),
    queryFn: () => getDashboardSummary(safeProjectId),
    enabled: safeProjectId.length > 0,
    refetchInterval: 10_000,
  });

  const proposalsQuery = useQuery({
    queryKey: projectQueryKeys.proposals.all(safeProjectId),
    queryFn: () => listProposals(safeProjectId),
    enabled: safeProjectId.length > 0,
    refetchInterval: 10_000,
  });

  if (!safeProjectId) {
    return (
      <PageShell title="Project Dashboard">
        <p>Invalid project ID.</p>
      </PageShell>
    );
  }

  if (dashboardQuery.isPending) {
    return (
      <PageShell title="Project Dashboard">
        <p>Loading dashboard...</p>
      </PageShell>
    );
  }

  if (dashboardQuery.isError) {
    return (
      <PageShell title="Project Dashboard">
        <p style={{ color: "var(--md-sys-color-error, red)" }}>
          Failed to load dashboard.
        </p>
      </PageShell>
    );
  }

  const summary = dashboardQuery.data;
  const pendingProposals = proposalsQuery.data?.filter(
    (p) => p.status === "pending",
  );
  const pendingCount = pendingProposals?.length ?? summary.pending_proposals;

  function toggleTargetDepartment(deptId: string) {
    setSelectedDeptIds((prev) => {
      if (prev.includes(deptId)) {
        return prev.filter((id) => id !== deptId);
      }
      return [...prev, deptId];
    });
    setChatOpen(true);
  }

  function clearTargetDepartments() {
    setSelectedDeptIds([]);
  }

  return (
    <>
    <ChatOverlay
      projectId={safeProjectId}
      departments={summary.departments}
      isOpen={chatOpen}
      onToggle={() => setChatOpen((prev) => !prev)}
      selectedDeptIds={selectedDeptIds}
      onToggleDept={toggleTargetDepartment}
      onClearTargets={clearTargetDepartments}
    />
    <PageShell
      title={summary.project.name}
      description={`Active tasks: ${String(summary.active_tasks)} | Completed today: ${String(summary.completed_tasks_today)}`}
      actions={
        <div style={{ display: "flex", gap: "8px", flexWrap: "wrap" }}>
          <button
            className={`button${executionStore.isRunning ? " secondary" : ""}`}
            onClick={() => startMutation.mutate()}
            disabled={startMutation.isPending || executionStore.isRunning}
          >
            {executionStore.isRunning
              ? "Running..."
              : startMutation.isPending
                ? "Starting..."
                : "Start Execution"}
          </button>
          <button
            className="button"
            onClick={() => setShowAddDept((prev) => !prev)}
          >
            {showAddDept ? "Cancel" : "+ Department"}
          </button>
          <Link
            to={`/projects/${encodeURIComponent(safeProjectId)}/graph`}
            className="button secondary"
            style={{ textDecoration: "none" }}
          >
            Direction Graph
          </Link>
          <Link
            to={`/projects/${encodeURIComponent(safeProjectId)}/proposals`}
            className="button secondary"
            style={{ textDecoration: "none" }}
          >
            Proposals ({String(pendingCount)} pending)
          </Link>
        </div>
      }
    >
      {/* Add Department Form */}
      {showAddDept && (
        <section style={{ marginBottom: "16px" }}>
          <AddDepartmentForm
            projectId={safeProjectId}
            onClose={() => setShowAddDept(false)}
          />
        </section>
      )}

      {/* Department Grid */}
      <section>
        {summary.departments.length === 0 && !showAddDept ? (
          <div
            className="section-card"
            style={{ textAlign: "center", padding: "40px 20px" }}
          >
            <p style={{ margin: "0 0 12px 0" }}>
              No departments yet. Add departments to get started.
            </p>
            <button
              className="button"
              onClick={() => setShowAddDept(true)}
            >
              + Add First Department
            </button>
          </div>
        ) : (
          <div className="dept-grid">
            {summary.departments.map((dept) => {
              const deptTasks = Object.entries(
                executionStore.runningTasks,
              ).filter(([, t]) => t.deptId === dept.id);
              const runningTaskInfos: RunningTaskInfo[] = deptTasks.map(
                ([taskId, t]) => ({
                  taskId,
                  title: t.title,
                  startedAt: t.startedAt,
                  lastActivityAt: t.lastActivityAt,
                  lastActivityMessage: t.lastActivityMessage,
                }),
              );
              return (
                <DepartmentCard
                  key={dept.id}
                  projectId={safeProjectId}
                  department={dept}
                  onDelete={() => handleDeleteDept(dept)}
                  isDeleting={
                    deleteDeptMutation.isPending &&
                    deleteDeptMutation.variables === dept.id
                  }
                  runningTaskCount={deptTasks.length}
                  runningTaskInfos={runningTaskInfos}
                  isSelected={selectedDeptIds.includes(dept.id)}
                  onToggleTarget={toggleTargetDepartment}
                />
              );
            })}
          </div>
        )}
      </section>

    </PageShell>
    </>
  );
}
