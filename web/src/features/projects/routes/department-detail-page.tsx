import { useQuery, useMutation, useQueryClient } from "@tanstack/react-query";
import { useParams, Link } from "react-router-dom";
import { useEffect, useState, useCallback } from "react";

import {
  listAgents,
  listTasks,
  getDepartment,
  createAgent,
  createTask,
  retryTask,
  cancelTask,
  respondToTask,
  updateAgent,
  deleteAgent,
  getAgentMemory,
  runPatrol,
  listDepartmentComms,
  getDepartmentBudget,
  getDeptModelRouting,
  upsertDeptModelRouting,
  deleteDeptModelRouting,
} from "@/shared/api/project-api";
import type { BudgetStatus, ModelRoutingRule } from "@/shared/api/project-api";
import { projectQueryKeys } from "@/shared/api/project-query-keys";
import type {
  Agent,
  AgentMemory,
  AgentType,
  CommsMessage,
  CreateAgentRequest,
  CreateTaskRequest,
  Department,
  DepartmentCategory,
  PatrolResult,
  Task,
  TaskPriority,
  TaskStatus,
  WsEvent,
} from "@/shared/types/project-types";
import { PageShell } from "@/shared/ui/components/page-shell";
import { usePageTitle } from "@/shared/ui/hooks/use-page-title";
import { useProjectWebSocket } from "@/shared/ui/hooks/use-project-websocket";
import { useExecutionStore } from "../store/execution-store";

const AGENT_TYPES: readonly AgentType[] = ["claude", "codex", "gemini"] as const;

const CATEGORY_LABELS: Record<string, string> = {
  backend: "Backend",
  frontend: "Frontend",
  mobile: "Mobile",
  ml: "ML / AI",
  devops: "DevOps",
  qa: "QA",
  design: "Design",
  finance: "Finance",
  business: "Business",
  marketing: "Marketing",
  legal: "Legal",
  hr: "HR",
};

function formatCategory(category: DepartmentCategory): string {
  if (typeof category === "string") {
    return CATEGORY_LABELS[category] ?? category;
  }
  return category.custom;
}

const TASK_STATUS_COLORS: Record<TaskStatus, string> = {
  queued: "#9e9e9e",
  running: "#2196f3",
  waiting_for_input: "#e040fb",
  blocked: "#f59e0b",
  completed: "#4caf50",
  failed: "#f44336",
  cancelled: "#ff9800",
};

const PRIORITY_ORDER: Record<TaskPriority, number> = {
  critical: 3,
  high: 2,
  normal: 1,
  low: 0,
};

const PRIORITY_COLORS: Record<TaskPriority, string> = {
  critical: "#f44336",
  high: "#ff9800",
  normal: "#2196f3",
  low: "#9e9e9e",
};

const PRIORITY_OPTIONS: readonly TaskPriority[] = ["low", "normal", "high", "critical"] as const;

function formatTimestamp(iso: string | null): string {
  if (!iso) {
    return "-";
  }

  return new Date(iso).toLocaleString();
}

interface AgentRowProps {
  projectId: string;
  deptId: string;
  agent: Agent;
  onDelete: () => void;
  isDeleting: boolean;
}

function AgentRow({
  projectId,
  deptId,
  agent,
  onDelete,
  isDeleting,
}: AgentRowProps) {
  const queryClient = useQueryClient();
  const [isSettingsOpen, setSettingsOpen] = useState(false);
  const [settingsName, setSettingsName] = useState(agent.name);
  const [settingsAgentType, setSettingsAgentType] = useState<AgentType>(
    agent.agent_type,
  );
  const [settingsRoleName, setSettingsRoleName] = useState(agent.role.name);
  const [settingsModelOverride, setSettingsModelOverride] = useState(
    agent.model_override ?? "",
  );

  useEffect(() => {
    if (isSettingsOpen) {
      return;
    }

    setSettingsName(agent.name);
    setSettingsAgentType(agent.agent_type);
    setSettingsRoleName(agent.role.name);
    setSettingsModelOverride(agent.model_override ?? "");
  }, [
    agent.name,
    agent.agent_type,
    agent.role.name,
    agent.model_override,
    isSettingsOpen,
  ]);

  const updateMutation = useMutation({
    mutationFn: () =>
      updateAgent(projectId, deptId, agent.id, {
        name: settingsName.trim(),
        agent_type: settingsAgentType,
        role: {
          ...agent.role,
          name: settingsRoleName.trim(),
        },
        model_override: settingsModelOverride.trim(),
      }),
    onSuccess: () => {
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.agents.all(projectId, deptId),
      });
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.departments.detail(projectId, deptId),
      });
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.dashboard.summary(projectId),
      });
      setSettingsOpen(false);
    },
  });

  function handleCloseSettings() {
    setSettingsName(agent.name);
    setSettingsAgentType(agent.agent_type);
    setSettingsRoleName(agent.role.name);
    setSettingsModelOverride(agent.model_override ?? "");
    setSettingsOpen(false);
  }

  function handleSaveSettings() {
    const trimmedName = settingsName.trim();
    const trimmedRoleName = settingsRoleName.trim();
    const trimmedModelOverride = settingsModelOverride.trim();
    const currentModelOverride = agent.model_override ?? "";

    if (!trimmedName || !trimmedRoleName) {
      return;
    }

    if (
      trimmedName === agent.name &&
      settingsAgentType === agent.agent_type &&
      trimmedRoleName === agent.role.name &&
      trimmedModelOverride === currentModelOverride
    ) {
      setSettingsOpen(false);
      return;
    }

    updateMutation.mutate();
  }

  return (
    <>
      <div className="agent-row">
        <span
          className={`agent-status-dot${agent.is_active ? " active" : ""}`}
        />
        <div className="agent-row-info">
          <div className="agent-row-header">
            <strong>{agent.name}</strong>
            <span className="agent-type-chip">{agent.agent_type}</span>
            {agent.model_override ? (
              <span className="agent-model-chip">{agent.model_override}</span>
            ) : null}
          </div>
          <div className="agent-row-meta">
            <span className="agent-role-name">{agent.role.name}</span>
            {agent.role.description ? (
              <span className="agent-role-desc">{agent.role.description}</span>
            ) : null}
          </div>
        </div>
        <div style={{ display: "flex", gap: "8px", alignItems: "center" }}>
          <button
            type="button"
            className="button secondary small"
            onClick={() => {
              if (isSettingsOpen) {
                handleCloseSettings();
                return;
              }
              setSettingsOpen(true);
            }}
            disabled={updateMutation.isPending}
          >
            Setting
          </button>
          <button
            type="button"
            className="button danger small"
            onClick={onDelete}
            disabled={isDeleting || updateMutation.isPending}
          >
            {isDeleting ? "..." : "Delete"}
          </button>
        </div>
      </div>

      {isSettingsOpen ? (
        <section
          className="section-card"
          style={{
            margin: "0 12px 12px 34px",
            padding: "14px",
            display: "grid",
            gap: "12px",
          }}
        >
          <div style={{ display: "grid", gap: "6px" }}>
            <label htmlFor={`agent-name-${agent.id}`}>Name</label>
            <input
              id={`agent-name-${agent.id}`}
              value={settingsName}
              onChange={(event) => setSettingsName(event.target.value)}
              placeholder="Agent name"
            />
          </div>

          <div style={{ display: "grid", gap: "6px" }}>
            <label htmlFor={`agent-type-${agent.id}`}>Provider</label>
            <select
              id={`agent-type-${agent.id}`}
              value={settingsAgentType}
              onChange={(event) =>
                setSettingsAgentType(event.target.value as AgentType)
              }
            >
              {AGENT_TYPES.map((type) => (
                <option key={type} value={type}>
                  {type}
                </option>
              ))}
            </select>
          </div>

          <div style={{ display: "grid", gap: "6px" }}>
            <label htmlFor={`agent-role-${agent.id}`}>Role name</label>
            <input
              id={`agent-role-${agent.id}`}
              value={settingsRoleName}
              onChange={(event) => setSettingsRoleName(event.target.value)}
              placeholder="Role name"
            />
          </div>

          <div style={{ display: "grid", gap: "6px" }}>
            <label htmlFor={`agent-model-${agent.id}`}>Model override</label>
            <input
              id={`agent-model-${agent.id}`}
              value={settingsModelOverride}
              onChange={(event) => setSettingsModelOverride(event.target.value)}
              placeholder="auto"
            />
          </div>

          {updateMutation.isError ? (
            <p style={{ margin: 0, color: "var(--md-sys-color-error, red)" }}>
              Failed to update agent:{" "}
              {updateMutation.error instanceof Error
                ? updateMutation.error.message
                : "Unknown error"}
            </p>
          ) : null}

          <div style={{ display: "flex", justifyContent: "flex-end", gap: "8px" }}>
            <button
              type="button"
              className="button secondary small"
              onClick={handleCloseSettings}
              disabled={updateMutation.isPending}
            >
              Cancel
            </button>
            <button
              type="button"
              className="button small"
              onClick={handleSaveSettings}
              disabled={
                updateMutation.isPending ||
                !settingsName.trim() ||
                !settingsRoleName.trim()
              }
            >
              {updateMutation.isPending ? "Saving..." : "Save"}
            </button>
          </div>
        </section>
      ) : null}
    </>
  );
}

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

interface TaskRowProps {
  task: Task;
  agents: Agent[];
  outputLines?: string[];
  startedAt?: number;
  lastActivityAt?: number;
  lastActivityMessage?: string;
  onRetry?: (taskId: string) => void;
  isRetrying?: boolean;
  onCancel?: (taskId: string) => void;
  isCancelling?: boolean;
  onRespond?: (taskId: string, response: string) => void;
  isResponding?: boolean;
}

function TaskRow({ task, agents, outputLines, startedAt, lastActivityAt, lastActivityMessage, onRetry, isRetrying, onCancel, isCancelling, onRespond, isResponding }: TaskRowProps) {
  const assignedAgent = agents.find((a) => a.id === task.assigned_agent_id);
  const canRetry = task.status === "failed" || task.status === "cancelled";
  const isRunning = task.status === "running";
  const isWaiting = task.status === "waiting_for_input";
  const [responseText, setResponseText] = useState("");
  const isCompleted = task.status === "completed";
  const now = useNowTick(isRunning);
  const elapsed = isRunning && startedAt && startedAt > 0 ? now - startedAt : 0;
  const isStale = isRunning && lastActivityAt && lastActivityAt > 0 ? now - lastActivityAt > STALE_THRESHOLD_MS : false;
  const [logExpanded, setLogExpanded] = useState(false);
  const [logFilter, setLogFilter] = useState("");
  const [resultExpanded, setResultExpanded] = useState(false);

  const hasOutput = outputLines && outputLines.length > 0;
  const filteredLines = hasOutput && logFilter
    ? outputLines.filter((line) => line.toLowerCase().includes(logFilter.toLowerCase()))
    : outputLines;

  return (
    <div className="task-row">
      <span
        className={`task-status-badge${isRunning ? " running" : ""}${isStale ? " stale" : ""}`}
        style={{ backgroundColor: isStale ? "#f59e0b" : TASK_STATUS_COLORS[task.status] }}
      >
        {task.status}
      </span>
      {task.priority !== "normal" ? (
        <span
          className="task-priority-badge"
          style={{ backgroundColor: PRIORITY_COLORS[task.priority], color: "#fff", fontSize: "10px", padding: "2px 6px", borderRadius: "4px", fontWeight: 600, textTransform: "uppercase" }}
        >
          {task.priority}
        </span>
      ) : null}
      {task.retry_count > 0 ? (
        <span
          className="task-retry-indicator"
          style={{ fontSize: "11px", color: "#ff9800", fontWeight: 500 }}
          title={task.retry_context?.previous_error ?? ""}
        >
          Retry {String(task.retry_count)}/{String(task.max_retries)}
        </span>
      ) : null}
      <div className="task-row-info">
        <div className="task-row-title-line">
          <strong>{task.title}</strong>
          {isRunning && elapsed > 0 && Number.isFinite(elapsed) ? (
            <span className={`task-elapsed${isStale ? " stale" : ""}`}>
              {formatElapsed(elapsed)}
            </span>
          ) : null}
          {task.result?.duration_sec != null ? (
            <span className="task-elapsed completed">
              {formatElapsed(task.result.duration_sec * 1000)}
            </span>
          ) : null}
        </div>
        {task.description && task.description !== task.title ? (
          <p className="task-row-desc">{task.description}</p>
        ) : null}
        {isRunning && lastActivityMessage ? (
          <p className={`task-activity-msg${isStale ? " stale" : ""}`}>{lastActivityMessage}</p>
        ) : null}
        {isRunning && isStale && !lastActivityMessage ? (
          <p className="task-activity-msg stale">Waiting for response...</p>
        ) : null}

        {/* Completed task result detail view */}
        {isCompleted && task.result ? (
          <div className="task-result-detail">
            <p className="task-row-result">{task.result.summary}</p>
            {task.result.files_changed.length > 0 ? (
              <div className="task-result-files">
                <button
                  type="button"
                  className="task-result-toggle"
                  onClick={() => setResultExpanded((prev) => !prev)}
                >
                  {resultExpanded ? "Hide" : "Show"} {String(task.result.files_changed.length)} changed file(s)
                </button>
                {resultExpanded ? (
                  <ul className="task-result-file-list">
                    {task.result.files_changed.map((f) => (
                      <li key={f}><code>{f}</code></li>
                    ))}
                  </ul>
                ) : null}
              </div>
            ) : null}
          </div>
        ) : null}

        {/* Failed task result */}
        {!isCompleted && task.result?.summary ? (
          <p className="task-row-result">{task.result.summary}</p>
        ) : null}

        {/* Log viewer with search and collapse */}
        {(isRunning || logExpanded) && hasOutput ? (
          <div className="task-output-viewer">
            <div className="task-output-toolbar">
              <input
                type="text"
                className="task-output-search"
                placeholder="Filter logs..."
                value={logFilter}
                onChange={(e) => setLogFilter(e.target.value)}
              />
              <span className="task-output-count">
                {String(filteredLines?.length ?? 0)} line(s)
              </span>
              <button
                type="button"
                className="task-output-toggle"
                onClick={() => setLogExpanded((prev) => !prev)}
              >
                {logExpanded ? "Collapse" : "Expand"}
              </button>
            </div>
            <pre className="task-output-pre">
              {(filteredLines ?? []).join("\n")}
            </pre>
          </div>
        ) : null}

        {/* Toggle for completed task logs */}
        {!isRunning && hasOutput && !logExpanded ? (
          <button
            type="button"
            className="task-output-expand-btn"
            onClick={() => setLogExpanded(true)}
          >
            Show execution logs ({String(outputLines.length)} lines)
          </button>
        ) : null}
      </div>
      <div className="task-row-meta">
        <span>{assignedAgent?.name ?? "Unassigned"}</span>
        <span>{formatTimestamp(task.created_at)}</span>
        {canRetry && onRetry ? (
          <button
            type="button"
            className="button small task-retry-btn"
            onClick={() => onRetry(task.id)}
            disabled={isRetrying}
          >
            {isRetrying ? "Retrying..." : "Retry"}
          </button>
        ) : null}
        {(isRunning || isWaiting) && onCancel ? (
          <button
            type="button"
            className="button small"
            style={{ backgroundColor: "#ff9800", color: "#fff" }}
            onClick={() => onCancel(task.id)}
            disabled={isCancelling}
          >
            {isCancelling ? "Cancelling..." : "Cancel"}
          </button>
        ) : null}
        {isWaiting && onRespond ? (() => {
          const lastInteraction = task.interactions?.[task.interactions.length - 1];
          const questionOptions = lastInteraction?.options ?? [];
          return (
          <div className="task-response-section" style={{ gridColumn: "1 / -1", marginTop: "8px" }}>
            <div className="task-question-banner" style={{
              background: "#f3e5f5", borderRadius: "6px", padding: "8px 12px",
              fontSize: "13px", color: "#7b1fa2", marginBottom: "6px",
              borderLeft: "3px solid #e040fb",
            }}>
              <strong>Agent asks:</strong> {lastInteraction?.question ?? ""}
            </div>
            {questionOptions.length > 0 ? (
              <div style={{ display: "flex", flexWrap: "wrap", gap: "6px", marginBottom: "6px" }}>
                {questionOptions.map((opt, i) => (
                  <button
                    key={i}
                    type="button"
                    style={{
                      padding: "5px 12px", borderRadius: "16px",
                      border: responseText === opt ? "2px solid #7b1fa2" : "1px solid #ce93d8",
                      background: responseText === opt ? "#e1bee7" : "#fce4ec00",
                      color: "#7b1fa2", fontSize: "12px", cursor: "pointer",
                      fontWeight: responseText === opt ? 600 : 400,
                      transition: "all 0.15s",
                    }}
                    onClick={() => setResponseText(opt)}
                  >
                    {opt}
                  </button>
                ))}
              </div>
            ) : null}
            <div style={{ display: "flex", gap: "6px" }}>
              <textarea
                className="task-response-input"
                placeholder={questionOptions.length > 0 ? "Pick an option above or type your own..." : "Type your response..."}
                value={responseText}
                onChange={(e) => setResponseText(e.target.value)}
                rows={2}
                style={{
                  flex: 1, resize: "vertical", padding: "6px 8px",
                  borderRadius: "4px", border: "1px solid #ccc",
                  fontSize: "13px", fontFamily: "inherit",
                }}
              />
              <button
                type="button"
                className="button small"
                style={{ backgroundColor: "#7b1fa2", color: "#fff", alignSelf: "flex-end" }}
                onClick={() => { onRespond(task.id, responseText); setResponseText(""); }}
                disabled={isResponding || !responseText.trim()}
              >
                {isResponding ? "Sending..." : "Respond"}
              </button>
            </div>
            {(task.continuation_count ?? 0) > 0 ? (
              <span style={{ fontSize: "11px", color: "#9e9e9e", marginTop: "4px" }}>
                Interaction {String(task.continuation_count ?? 0)}/{String(5)}
              </span>
            ) : null}
          </div>
          );
        })() : null}
      </div>
    </div>
  );
}

interface AddAgentFormProps {
  projectId: string;
  deptId: string;
  onClose: () => void;
}

function AddAgentForm({ projectId, deptId, onClose }: AddAgentFormProps) {
  const queryClient = useQueryClient();
  const [name, setName] = useState("");
  const [agentType, setAgentType] = useState<AgentType>("claude");

  const mutation = useMutation({
    mutationFn: (data: CreateAgentRequest) =>
      createAgent(projectId, deptId, data),
    onSuccess: () => {
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.agents.all(projectId, deptId),
      });
      onClose();
    },
  });

  function handleSubmit(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();

    const trimmedName = name.trim();

    if (!trimmedName) {
      return;
    }

    mutation.mutate({
      name: trimmedName,
      agent_type: agentType,
      role: {
        name: agentType,
        description: "",
        capabilities: [],
      },
    });
  }

  return (
    <form onSubmit={handleSubmit} className="section-card form-grid">
      <h4 style={{ margin: "0 0 8px 0" }}>Add Agent</h4>
      <div className="form-field">
        <label htmlFor="agent-name">Name</label>
        <input
          id="agent-name"
          placeholder="Agent name"
          value={name}
          onChange={(event) => setName(event.target.value)}
          required
        />
      </div>
      <div className="form-field">
        <label htmlFor="agent-type">Type</label>
        <select
          id="agent-type"
          value={agentType}
          onChange={(event) =>
            setAgentType(event.target.value as AgentType)
          }
        >
          {AGENT_TYPES.map((t) => (
            <option key={t} value={t}>
              {t}
            </option>
          ))}
        </select>
      </div>
      <div style={{ display: "flex", gap: "8px", marginTop: "8px" }}>
        <button
          className="button"
          type="submit"
          disabled={!name.trim() || mutation.isPending}
        >
          {mutation.isPending ? "Adding..." : "Add Agent"}
        </button>
        <button
          className="button secondary"
          type="button"
          onClick={onClose}
        >
          Cancel
        </button>
      </div>
      {mutation.isError ? (
        <p style={{ color: "var(--md-sys-color-error, red)" }}>
          Failed to add agent:{" "}
          {mutation.error instanceof Error
            ? mutation.error.message
            : "Unknown error"}
        </p>
      ) : null}
    </form>
  );
}

interface AddTaskFormProps {
  projectId: string;
  deptId: string;
  agents: Agent[];
  onClose: () => void;
}

function AddTaskForm({ projectId, deptId, agents, onClose }: AddTaskFormProps) {
  const queryClient = useQueryClient();
  const [title, setTitle] = useState("");
  const [description, setDescription] = useState("");
  const [assignedAgentId, setAssignedAgentId] = useState(
    agents.length > 0 ? agents[0]?.id ?? "" : "",
  );
  const [priority, setPriority] = useState<TaskPriority>("normal");
  const [maxRetries, setMaxRetries] = useState(0);

  const mutation = useMutation({
    mutationFn: (data: CreateTaskRequest) =>
      createTask(projectId, deptId, data),
    onSuccess: () => {
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.tasks.all(projectId, deptId),
      });
      onClose();
    },
  });

  function handleSubmit(event: React.FormEvent<HTMLFormElement>) {
    event.preventDefault();

    const trimmedTitle = title.trim();
    const trimmedDescription = description.trim();

    if (!trimmedTitle || !trimmedDescription || !assignedAgentId) {
      return;
    }

    mutation.mutate({
      title: trimmedTitle,
      description: trimmedDescription,
      assigned_agent_id: assignedAgentId,
      priority: priority !== "normal" ? priority : undefined,
      max_retries: maxRetries > 0 ? maxRetries : undefined,
    });
  }

  return (
    <form onSubmit={handleSubmit} className="section-card form-grid">
      <h4 style={{ margin: "0 0 8px 0" }}>Add Task</h4>
      <div className="form-field">
        <label htmlFor="task-title">Title</label>
        <input
          id="task-title"
          placeholder="Task title"
          value={title}
          onChange={(event) => setTitle(event.target.value)}
          required
        />
      </div>
      <div className="form-field">
        <label htmlFor="task-description">Description</label>
        <input
          id="task-description"
          placeholder="Task description"
          value={description}
          onChange={(event) => setDescription(event.target.value)}
          required
        />
      </div>
      <div className="form-field">
        <label htmlFor="task-agent">Assign to Agent</label>
        <select
          id="task-agent"
          value={assignedAgentId}
          onChange={(event) => setAssignedAgentId(event.target.value)}
        >
          {agents.length === 0 ? (
            <option value="">No agents available</option>
          ) : null}
          {agents.map((agent) => (
            <option key={agent.id} value={agent.id}>
              {agent.name} ({agent.agent_type})
            </option>
          ))}
        </select>
      </div>
      <div style={{ display: "flex", gap: "12px" }}>
        <div className="form-field" style={{ flex: 1 }}>
          <label htmlFor="task-priority">Priority</label>
          <select
            id="task-priority"
            value={priority}
            onChange={(event) => setPriority(event.target.value as TaskPriority)}
          >
            {PRIORITY_OPTIONS.map((p) => (
              <option key={p} value={p}>{p}</option>
            ))}
          </select>
        </div>
        <div className="form-field" style={{ flex: 1 }}>
          <label htmlFor="task-retries">Max Retries</label>
          <input
            id="task-retries"
            type="number"
            min={0}
            max={5}
            value={maxRetries}
            onChange={(event) => setMaxRetries(Math.min(5, Math.max(0, Number(event.target.value))))}
          />
        </div>
      </div>
      <div style={{ display: "flex", gap: "8px", marginTop: "8px" }}>
        <button
          className="button"
          type="submit"
          disabled={
            !title.trim() ||
            !description.trim() ||
            !assignedAgentId ||
            mutation.isPending
          }
        >
          {mutation.isPending ? "Adding..." : "Add Task"}
        </button>
        <button
          className="button secondary"
          type="button"
          onClick={onClose}
        >
          Cancel
        </button>
      </div>
      {mutation.isError ? (
        <p style={{ color: "var(--md-sys-color-error, red)" }}>
          Failed to add task:{" "}
          {mutation.error instanceof Error
            ? mutation.error.message
            : "Unknown error"}
        </p>
      ) : null}
    </form>
  );
}

// ---------------------------------------------------------------------------
// Agent Memory Section
// ---------------------------------------------------------------------------

function AgentMemorySection({
  projectId,
  deptId,
  agentId,
}: {
  projectId: string;
  deptId: string;
  agentId: string;
}) {
  const memoryQuery = useQuery({
    queryKey: projectQueryKeys.learning.memory(projectId, deptId, agentId),
    queryFn: () => getAgentMemory(projectId, deptId, agentId),
    enabled: projectId.length > 0 && deptId.length > 0 && agentId.length > 0,
    staleTime: 30_000,
  });

  const memory: AgentMemory | undefined = memoryQuery.data;

  if (memoryQuery.isPending) return <p>Loading memory...</p>;
  if (!memory) return null;

  const hasData =
    memory.familiar_files.length > 0 ||
    memory.conventions.length > 0 ||
    memory.preferred_approaches.length > 0;

  if (!hasData && memory.total_completed === 0 && memory.total_failed === 0) {
    return null;
  }

  return (
    <section className="section-card agent-memory-section" style={{ marginTop: "16px" }}>
      <h3 style={{ margin: "0 0 12px 0" }}>Agent Memory</h3>

      <div className="memory-stats-row" style={{ marginBottom: "12px" }}>
        <span style={{ color: "#4caf50" }}>
          Completed: {String(memory.total_completed)}
        </span>
        <span style={{ color: memory.total_failed > 0 ? "#f44336" : undefined }}>
          Failed: {String(memory.total_failed)}
        </span>
      </div>

      {memory.familiar_files.length > 0 ? (
        <div style={{ marginBottom: "12px" }}>
          <h4 style={{ margin: "0 0 6px 0", fontSize: "13px", color: "#94a3b8" }}>
            Familiar Files
          </h4>
          <div className="memory-files-list">
            {memory.familiar_files.map((f) => (
              <span key={f} className="memory-file-chip">{f}</span>
            ))}
          </div>
        </div>
      ) : null}

      {memory.conventions.length > 0 ? (
        <div style={{ marginBottom: "12px" }}>
          <h4 style={{ margin: "0 0 6px 0", fontSize: "13px", color: "#94a3b8" }}>
            Conventions
          </h4>
          <div style={{ display: "flex", flexDirection: "column", gap: "4px" }}>
            {memory.conventions.map((c) => (
              <div key={c.pattern} className="memory-convention-row">
                <code>{c.pattern}</code>
                <span>{c.description}</span>
                <span style={{ color: "#64748b", fontSize: "11px" }}>
                  ({String(c.frequency)}x)
                </span>
              </div>
            ))}
          </div>
        </div>
      ) : null}

      {memory.preferred_approaches.length > 0 ? (
        <div>
          <h4 style={{ margin: "0 0 6px 0", fontSize: "13px", color: "#94a3b8" }}>
            Preferred Approaches
          </h4>
          <ul style={{ margin: 0, paddingLeft: "20px" }}>
            {memory.preferred_approaches.map((a, i) => (
              <li key={i} style={{ fontSize: "13px", marginBottom: "2px" }}>{a}</li>
            ))}
          </ul>
        </div>
      ) : null}
    </section>
  );
}

function CommsBrowser({ projectId, deptId }: { projectId: string; deptId: string }) {
  const [expanded, setExpanded] = useState(true);

  const commsQuery = useQuery({
    queryKey: projectQueryKeys.comms.all(projectId, deptId),
    queryFn: () => listDepartmentComms(projectId, deptId),
    enabled: projectId.length > 0 && deptId.length > 0,
    staleTime: 30_000,
  });

  const messages: CommsMessage[] = commsQuery.data ?? [];

  if (messages.length === 0) {
    return null;
  }

  const typeIcons: Record<string, string> = { share: "\ud83d\udce4", propose: "\ud83d\udce8", suggest: "\ud83d\udca1" };
  const typeColors: Record<string, string> = { share: "#9c27b0", propose: "#ff9800", suggest: "#00bcd4" };
  const impactColors: Record<string, string> = { low: "#9e9e9e", medium: "#ff9800", high: "#f44336" };

  // Group by message_type (thread grouping)
  const threads = new Map<string, CommsMessage[]>();
  for (const msg of messages) {
    const key = msg.message_type;
    const existing = threads.get(key);
    if (existing) {
      existing.push(msg);
    } else {
      threads.set(key, [msg]);
    }
  }

  return (
    <section className="section-card" style={{ marginTop: "16px" }}>
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          marginBottom: expanded ? "12px" : 0,
          cursor: "pointer",
        }}
        onClick={() => setExpanded((prev) => !prev)}
      >
        <h3 style={{ margin: 0 }}>
          Communications ({String(messages.length)})
        </h3>
        <span style={{ fontSize: "12px", color: "var(--ac-ref-color-slate400, #94a3b8)" }}>
          {expanded ? "Collapse" : "Expand"}
        </span>
      </div>

      {expanded ? (
        <div style={{ display: "flex", flexDirection: "column", gap: "16px" }}>
          {Array.from(threads.entries()).map(([threadType, threadMsgs]) => (
            <div key={threadType}>
              <div style={{ display: "flex", alignItems: "center", gap: "6px", marginBottom: "8px" }}>
                <span style={{ fontSize: "16px" }}>{typeIcons[threadType] ?? "\ud83d\udce9"}</span>
                <strong style={{ fontSize: "0.8125rem", textTransform: "capitalize" }}>
                  {threadType} ({String(threadMsgs.length)})
                </strong>
              </div>
              <div style={{ display: "flex", flexDirection: "column", gap: "6px" }}>
                {threadMsgs.map((msg) => {
                  const isOutgoing = msg.direction === "outgoing";
                  return (
                    <div
                      key={msg.id}
                      style={{
                        padding: "10px 14px",
                        borderRadius: "10px",
                        background: isOutgoing
                          ? "rgba(33, 150, 243, 0.08)"
                          : "rgba(76, 175, 80, 0.08)",
                        borderLeft: isOutgoing ? "3px solid #2196f3" : "none",
                        borderRight: !isOutgoing ? "3px solid #4caf50" : "none",
                        marginLeft: isOutgoing ? "0" : "24px",
                        marginRight: isOutgoing ? "24px" : "0",
                      }}
                    >
                      <div style={{ display: "flex", gap: "6px", alignItems: "center", flexWrap: "wrap", marginBottom: "4px" }}>
                        <span
                          style={{
                            fontSize: "10px",
                            fontWeight: 600,
                            padding: "2px 6px",
                            borderRadius: "4px",
                            color: "#fff",
                            backgroundColor: impactColors[msg.impact] ?? "#666",
                            textTransform: "uppercase",
                          }}
                        >
                          {msg.impact}
                        </span>
                        <strong style={{ fontSize: "0.8125rem", flex: 1 }}>{msg.title}</strong>
                        <span style={{ fontSize: "10px", color: isOutgoing ? "#2196f3" : "#4caf50", fontWeight: 600, textTransform: "uppercase" }}>
                          {msg.direction}
                        </span>
                      </div>
                      {msg.content ? (
                        <p style={{ margin: "4px 0 0 0", fontSize: "0.8125rem", color: "var(--ac-ref-color-slate300, #cbd5e1)", whiteSpace: "pre-wrap" }}>
                          {msg.content}
                        </p>
                      ) : null}
                      {msg.targets.length > 0 ? (
                        <div style={{ marginTop: "6px", display: "flex", gap: "4px", flexWrap: "wrap" }}>
                          {msg.targets.map((t) => (
                            <span
                              key={t}
                              style={{
                                fontSize: "10px",
                                padding: "2px 6px",
                                borderRadius: "4px",
                                background: "rgba(255,255,255,0.06)",
                                color: "var(--ac-ref-color-slate400, #94a3b8)",
                              }}
                            >
                              {t}
                            </span>
                          ))}
                        </div>
                      ) : null}
                    </div>
                  );
                })}
              </div>
            </div>
          ))}
        </div>
      ) : null}
    </section>
  );
}

function DepartmentBudgetBar({ projectId, deptId }: { projectId: string; deptId: string }) {
  const budgetQuery = useQuery({
    queryKey: projectQueryKeys.budget.department(projectId, deptId),
    queryFn: () => getDepartmentBudget(projectId, deptId),
    enabled: projectId.length > 0 && deptId.length > 0,
  });

  const data = budgetQuery.data;
  if (!data || data.budget_config.monthly_limit_usd == null) return null;

  const status: BudgetStatus = data.status;
  const pct = Math.min(status.usage_pct * 100, 100);
  const barColor = status.exceeded ? "#f44336" : status.alert ? "#ff9800" : "#4caf50";

  return (
    <div className="section-card" style={{ marginBottom: "16px", padding: "12px 16px" }}>
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: "6px" }}>
        <span style={{ fontSize: "13px", fontWeight: 600 }}>Department Budget</span>
        <span style={{ fontSize: "12px", color: "#999" }}>
          ${status.monthly_total.toFixed(2)} / ${(status.monthly_limit ?? 0).toFixed(2)} USD
        </span>
      </div>
      <div style={{ background: "#1a1a2e", borderRadius: "4px", height: "8px", overflow: "hidden" }}>
        <div style={{ width: `${String(pct)}%`, height: "100%", background: barColor, borderRadius: "4px", transition: "width 0.3s" }} />
      </div>
      <div style={{ fontSize: "11px", color: "#999", marginTop: "4px" }}>
        {pct.toFixed(1)}% used
        {status.exceeded ? " — EXCEEDED" : status.alert ? " — Alert threshold reached" : ""}
        {" "}({data.budget_config.enforcement_mode} mode)
      </div>
    </div>
  );
}

export function DepartmentDetailPage() {
  const { projectId, deptId } = useParams<{
    projectId: string;
    deptId: string;
  }>();
  const safeProjectId = projectId ?? "";
  const safeDeptId = deptId ?? "";
  const queryClient = useQueryClient();

  const deptQuery = useQuery({
    queryKey: projectQueryKeys.departments.detail(safeProjectId, safeDeptId),
    queryFn: () => getDepartment(safeProjectId, safeDeptId),
    enabled: safeProjectId.length > 0 && safeDeptId.length > 0,
  });

  const dept: Department | undefined = deptQuery.data;
  usePageTitle(dept?.name ?? "Department");

  const [showAddAgent, setShowAddAgent] = useState(false);
  const [showAddTask, setShowAddTask] = useState(false);

  const deleteAgentMutation = useMutation({
    mutationFn: (agentId: string) =>
      deleteAgent(safeProjectId, safeDeptId, agentId),
    onSuccess: () => {
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.agents.all(safeProjectId, safeDeptId),
      });
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.projects.all,
      });
    },
  });

  function handleDeleteAgent(agent: Agent) {
    if (!window.confirm(`Delete agent "${agent.name}"?`)) return;
    deleteAgentMutation.mutate(agent.id);
  }

  const agentsQuery = useQuery({
    queryKey: projectQueryKeys.agents.all(safeProjectId, safeDeptId),
    queryFn: () => listAgents(safeProjectId, safeDeptId),
    enabled: safeProjectId.length > 0 && safeDeptId.length > 0,
  });

  const tasksQuery = useQuery({
    queryKey: projectQueryKeys.tasks.all(safeProjectId, safeDeptId),
    queryFn: () => listTasks(safeProjectId, safeDeptId),
    enabled: safeProjectId.length > 0 && safeDeptId.length > 0,
  });

  const retryMutation = useMutation({
    mutationFn: (taskId: string) =>
      retryTask(safeProjectId, safeDeptId, taskId),
    onSuccess: () => {
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.tasks.all(safeProjectId, safeDeptId),
      });
    },
  });

  const cancelMutation = useMutation({
    mutationFn: (taskId: string) =>
      cancelTask(safeProjectId, safeDeptId, taskId),
    onSuccess: () => {
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.tasks.all(safeProjectId, safeDeptId),
      });
    },
  });

  const respondMutation = useMutation({
    mutationFn: ({ taskId, response }: { taskId: string; response: string }) =>
      respondToTask(safeProjectId, safeDeptId, taskId, response),
    onSuccess: () => {
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.tasks.all(safeProjectId, safeDeptId),
      });
    },
  });

  const [patrolResult, setPatrolResult] = useState<PatrolResult | null>(null);

  const patrolMutation = useMutation({
    mutationFn: () => runPatrol(safeProjectId, safeDeptId),
    onSuccess: (result) => {
      setPatrolResult(result);
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.proposals.all(safeProjectId),
      });
    },
  });

  const executionStore = useExecutionStore();

  const handleWsEvent = useCallback(
    (event: WsEvent) => {
      executionStore.handleWsEvent(event);
      if (
        event.type === "task:started" ||
        event.type === "task:completed" ||
        event.type === "task:failed" ||
        event.type === "task:cancelled" ||
        event.type === "task:retrying"
      ) {
        void queryClient.invalidateQueries({
          queryKey: projectQueryKeys.tasks.all(safeProjectId, safeDeptId),
        });
        void queryClient.invalidateQueries({
          queryKey: projectQueryKeys.departments.detail(safeProjectId, safeDeptId),
        });
      }
    },
    [executionStore, queryClient, safeProjectId, safeDeptId],
  );

  useProjectWebSocket(safeProjectId, { onEvent: handleWsEvent });

  if (!safeProjectId || !safeDeptId) {
    return (
      <PageShell title="Department">
        <p>Invalid department or project ID.</p>
      </PageShell>
    );
  }

  const agents = agentsQuery.data ?? [];
  const tasks = tasksQuery.data ?? [];
  const hasAgentSlotAvailable = agents.length === 0;
  const queuedCount = tasks.filter((t) => t.status === "queued").length;

  return (
    <PageShell
      title={dept?.name ?? "Department"}
      description={
        dept
          ? `${formatCategory(dept.category)}${dept.description ? ` — ${dept.description}` : ""}`
          : undefined
      }
      actions={
        <div style={{ display: "flex", gap: "8px", alignItems: "center" }}>
          <button
            type="button"
            className="button small"
            onClick={() => patrolMutation.mutate()}
            disabled={patrolMutation.isPending}
          >
            {patrolMutation.isPending ? "Running..." : "Run Patrol"}
          </button>
          <Link
            to={`/projects/${encodeURIComponent(safeProjectId)}`}
            className="button secondary"
            style={{ textDecoration: "none" }}
          >
            Back to Project
          </Link>
        </div>
      }
    >
      {/* Department Info */}
      {dept?.workdir ? (
        <div className="dept-info-bar">
          <span className="dept-info-label">Working Directory</span>
          <code className="dept-info-path">{dept.workdir}</code>
        </div>
      ) : null}

      {/* Patrol Result */}
      {patrolResult ? (
        <div
          className="section-card"
          style={{
            marginBottom: "16px",
            padding: "12px 16px",
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
          }}
        >
          <span style={{ fontSize: "13px" }}>
            Patrol: {String(patrolResult.suggestions_count)} suggestion(s), {String(patrolResult.proposals_created)} proposal(s) created
          </span>
          <button
            type="button"
            className="button secondary small"
            onClick={() => setPatrolResult(null)}
          >
            Dismiss
          </button>
        </div>
      ) : null}

      {patrolMutation.isError ? (
        <div className="section-card" style={{ marginBottom: "16px", padding: "12px 16px", color: "var(--md-sys-color-error, red)" }}>
          Patrol failed: {patrolMutation.error instanceof Error ? patrolMutation.error.message : "Unknown error"}
        </div>
      ) : null}

      {/* Department Budget */}
      <DepartmentBudgetBar projectId={safeProjectId} deptId={safeDeptId} />

      {/* Agents Section */}
      <section className="section-card">
        <div
          style={{
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
            marginBottom: "12px",
          }}
        >
          <h3 style={{ margin: 0 }}>
            Agents ({String(agents.length)})
          </h3>
          <button
            className="button"
            onClick={() => setShowAddAgent(!showAddAgent)}
            disabled={!hasAgentSlotAvailable}
          >
            {showAddAgent ? "Cancel" : hasAgentSlotAvailable ? "Add Agent" : "Agent Assigned"}
          </button>
        </div>

        {!hasAgentSlotAvailable ? (
          <p style={{ margin: "0 0 12px 0", color: "var(--ac-ref-color-slate400, #94a3b8)" }}>
            Each node supports only one agent.
          </p>
        ) : null}

        {showAddAgent && hasAgentSlotAvailable ? (
          <AddAgentForm
            projectId={safeProjectId}
            deptId={safeDeptId}
            onClose={() => setShowAddAgent(false)}
          />
        ) : null}

        {agentsQuery.isPending ? <p>Loading agents...</p> : null}
        {agentsQuery.isError ? (
          <p style={{ color: "var(--md-sys-color-error, red)" }}>
            Failed to load agents.
          </p>
        ) : null}
        {agentsQuery.isSuccess && agents.length === 0 ? (
          <p
            style={{
              textAlign: "center",
              color: "var(--md-sys-color-on-surface-variant, #999)",
              padding: "20px 0",
            }}
          >
            No agents in this department.
          </p>
        ) : null}
        {agents.map((agent) => (
          <AgentRow
            key={agent.id}
            projectId={safeProjectId}
            deptId={safeDeptId}
            agent={agent}
            onDelete={() => handleDeleteAgent(agent)}
            isDeleting={
              deleteAgentMutation.isPending &&
              deleteAgentMutation.variables === agent.id
            }
          />
        ))}
      </section>

      {/* Agent Memory Section */}
      {agents.length > 0 ? (
        <AgentMemorySection
          projectId={safeProjectId}
          deptId={safeDeptId}
          agentId={agents[0]?.id ?? ""}
        />
      ) : null}

      {/* Tasks Section */}
      <section className="section-card" style={{ marginTop: "16px" }}>
        <div
          style={{
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
            marginBottom: "12px",
          }}
        >
          <h3 style={{ margin: 0 }}>
            Tasks ({String(tasks.length)})
            {queuedCount > 0 ? (
              <span style={{ fontSize: "12px", color: "#ff9800", marginLeft: "8px", fontWeight: 400 }}>
                {String(queuedCount)} queued
              </span>
            ) : null}
          </h3>
          <button
            className="button"
            onClick={() => setShowAddTask(!showAddTask)}
            disabled={agents.length === 0}
          >
            {showAddTask ? "Cancel" : "Add Task"}
          </button>
        </div>

        {showAddTask ? (
          <AddTaskForm
            projectId={safeProjectId}
            deptId={safeDeptId}
            agents={agents}
            onClose={() => setShowAddTask(false)}
          />
        ) : null}

        {tasksQuery.isPending ? <p>Loading tasks...</p> : null}
        {tasksQuery.isError ? (
          <p style={{ color: "var(--md-sys-color-error, red)" }}>
            Failed to load tasks.
          </p>
        ) : null}
        {tasksQuery.isSuccess && tasks.length === 0 ? (
          <p
            style={{
              textAlign: "center",
              color: "var(--md-sys-color-on-surface-variant, #999)",
              padding: "20px 0",
            }}
          >
            No tasks in this department.
          </p>
        ) : null}
        {[...tasks].sort((a, b) => PRIORITY_ORDER[b.priority] - PRIORITY_ORDER[a.priority]).map((task) => {
          const rt = executionStore.runningTasks[task.id];
          return (
            <TaskRow
              key={task.id}
              task={task}
              agents={agents}
              outputLines={executionStore.taskOutputs.get(task.id)}
              startedAt={rt?.startedAt}
              lastActivityAt={rt?.lastActivityAt}
              lastActivityMessage={rt?.lastActivityMessage}
              onRetry={(taskId) => retryMutation.mutate(taskId)}
              isRetrying={
                retryMutation.isPending &&
                retryMutation.variables === task.id
              }
              onCancel={(taskId) => cancelMutation.mutate(taskId)}
              isCancelling={
                cancelMutation.isPending &&
                cancelMutation.variables === task.id
              }
              onRespond={(taskId, response) => respondMutation.mutate({ taskId, response })}
              isResponding={respondMutation.isPending}
            />
          );
        })}
      </section>

      {/* Department Model Routing */}
      <DeptRoutingSection projectId={safeProjectId} deptId={safeDeptId} />

      {/* Communications Browser */}
      <CommsBrowser projectId={safeProjectId} deptId={safeDeptId} />
    </PageShell>
  );
}

// ---------------------------------------------------------------------------
// Department Model Routing Override
// ---------------------------------------------------------------------------

function DeptRoutingSection({ projectId, deptId }: { projectId: string; deptId: string }) {
  const queryClient = useQueryClient();
  const [showForm, setShowForm] = useState(false);
  const [formCat, setFormCat] = useState("");
  const [formModel, setFormModel] = useState("");
  const [formFallback, setFormFallback] = useState("");
  const [formCostWeight, setFormCostWeight] = useState(0.3);

  const routingQuery = useQuery({
    queryKey: projectQueryKeys.deptModelRouting.all(projectId, deptId),
    queryFn: () => getDeptModelRouting(projectId, deptId),
  });

  const upsertMutation = useMutation({
    mutationFn: (params: { category: string; rule: ModelRoutingRule }) =>
      upsertDeptModelRouting(projectId, deptId, params.category, params.rule),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: projectQueryKeys.deptModelRouting.all(projectId, deptId) });
      setShowForm(false);
      setFormCat("");
      setFormModel("");
      setFormFallback("");
    },
  });

  const deleteMutation = useMutation({
    mutationFn: (category: string) => deleteDeptModelRouting(projectId, deptId, category),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: projectQueryKeys.deptModelRouting.all(projectId, deptId) });
    },
  });

  const routing = routingQuery.data?.routing ?? {};
  const entries = Object.entries(routing);

  return (
    <section style={{ marginTop: "24px" }}>
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: "8px" }}>
        <h3 style={{ margin: 0, fontSize: "15px", color: "#e0e0e0" }}>Model Routing Overrides</h3>
        <button
          onClick={() => setShowForm(!showForm)}
          style={{
            padding: "4px 10px",
            background: "#2196f3",
            color: "#fff",
            border: "none",
            borderRadius: "4px",
            cursor: "pointer",
            fontSize: "12px",
          }}
        >
          {showForm ? "Cancel" : "+ Add Rule"}
        </button>
      </div>

      {showForm && (
        <div style={{ display: "flex", gap: "8px", marginBottom: "10px", flexWrap: "wrap", alignItems: "flex-end" }}>
          <div>
            <label style={{ fontSize: "11px", color: "#999", display: "block" }}>Category</label>
            <input
              value={formCat}
              onChange={(e) => setFormCat(e.target.value)}
              placeholder="e.g. coding"
              style={inputStyle}
            />
          </div>
          <div>
            <label style={{ fontSize: "11px", color: "#999", display: "block" }}>Preferred Model</label>
            <input
              value={formModel}
              onChange={(e) => setFormModel(e.target.value)}
              placeholder="claude-sonnet"
              style={inputStyle}
            />
          </div>
          <div>
            <label style={{ fontSize: "11px", color: "#999", display: "block" }}>Fallback</label>
            <input
              value={formFallback}
              onChange={(e) => setFormFallback(e.target.value)}
              placeholder="optional"
              style={inputStyle}
            />
          </div>
          <div>
            <label style={{ fontSize: "11px", color: "#999", display: "block" }}>Cost Weight</label>
            <input
              type="number"
              min={0}
              max={1}
              step={0.1}
              value={formCostWeight}
              onChange={(e) => setFormCostWeight(Number(e.target.value))}
              style={{ ...inputStyle, width: "60px" }}
            />
          </div>
          <button
            onClick={() => {
              if (!formCat || !formModel) return;
              upsertMutation.mutate({
                category: formCat,
                rule: {
                  preferred_model: formModel,
                  fallback_model: formFallback || undefined,
                  cost_weight: formCostWeight,
                },
              });
            }}
            disabled={upsertMutation.isPending}
            style={{
              padding: "5px 12px",
              background: "#4caf50",
              color: "#fff",
              border: "none",
              borderRadius: "4px",
              cursor: "pointer",
              fontSize: "12px",
            }}
          >
            Save
          </button>
        </div>
      )}

      {entries.length === 0 ? (
        <p style={{ color: "#666", fontSize: "12px" }}>
          No department-level routing overrides. Project-level rules will apply.
        </p>
      ) : (
        <table style={{ width: "100%", borderCollapse: "collapse", fontSize: "12px" }}>
          <thead>
            <tr style={{ borderBottom: "1px solid #333" }}>
              <th style={thStyle}>Category</th>
              <th style={thStyle}>Preferred Model</th>
              <th style={thStyle}>Fallback</th>
              <th style={thStyle}>Cost Weight</th>
              <th style={{ ...thStyle, textAlign: "right" }}>Actions</th>
            </tr>
          </thead>
          <tbody>
            {entries.map(([cat, rule]) => (
              <tr key={cat} style={{ borderBottom: "1px solid #222" }}>
                <td style={tdStyle}>{cat}</td>
                <td style={tdStyle}>{rule.preferred_model}</td>
                <td style={tdStyle}>{rule.fallback_model ?? "-"}</td>
                <td style={tdStyle}>{rule.cost_weight}</td>
                <td style={{ ...tdStyle, textAlign: "right" }}>
                  <button
                    onClick={() => deleteMutation.mutate(cat)}
                    disabled={deleteMutation.isPending}
                    style={{
                      padding: "2px 8px",
                      background: "#6b2a2a",
                      color: "#ff6b6b",
                      border: "none",
                      borderRadius: "4px",
                      cursor: "pointer",
                      fontSize: "11px",
                    }}
                  >
                    Delete
                  </button>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </section>
  );
}

const inputStyle: React.CSSProperties = {
  padding: "5px 8px",
  background: "#1a1a2e",
  color: "#e0e0e0",
  border: "1px solid #555",
  borderRadius: "4px",
  fontSize: "12px",
};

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
