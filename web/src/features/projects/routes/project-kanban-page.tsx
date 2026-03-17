import { useQuery, useMutation, useQueryClient } from "@tanstack/react-query";
import { useParams, Link } from "react-router-dom";
import { useState, useCallback, useEffect, useRef } from "react";

import { listProjectTasks, listDepartments, cancelTask, retryTask } from "@/shared/api/project-api";
import { projectQueryKeys } from "@/shared/api/project-query-keys";
import type {
  EnrichedTask,
  TaskStatus,
  TaskPriority,
  Department,
  WsEvent,
} from "@/shared/types/project-types";
import { PageShell } from "@/shared/ui/components/page-shell";
import { usePageTitle } from "@/shared/ui/hooks/use-page-title";
import { useProjectWebSocket } from "@/shared/ui/hooks/use-project-websocket";

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

const KANBAN_COLUMNS: { status: TaskStatus; label: string; color: string }[] = [
  { status: "queued", label: "Queued", color: "#64748b" },
  { status: "running", label: "Running", color: "#3b82f6" },
  { status: "waiting_for_input", label: "Waiting", color: "#f59e0b" },
  { status: "completed", label: "Completed", color: "#22c55e" },
  { status: "failed", label: "Failed", color: "#ef4444" },
];

const PRIORITY_BADGE: Record<TaskPriority, { label: string; color: string } | null> = {
  low: null,
  normal: null,
  high: { label: "HIGH", color: "#f59e0b" },
  critical: { label: "CRIT", color: "#ef4444" },
};

const PRIORITY_ORDER: Record<TaskPriority, number> = {
  critical: 0,
  high: 1,
  normal: 2,
  low: 3,
};

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

function formatElapsed(startedAt: string | null): string {
  if (!startedAt) return "";
  const diff = Math.floor((Date.now() - new Date(startedAt).getTime()) / 1000);
  if (diff < 0) return "";
  const m = Math.floor(diff / 60);
  const s = diff % 60;
  return `${m}m ${s.toString().padStart(2, "0")}s`;
}

function formatDuration(sec: number): string {
  if (sec < 60) return `${sec}s`;
  const m = Math.floor(sec / 60);
  const s = sec % 60;
  return `${m}m ${s.toString().padStart(2, "0")}s`;
}

// ---------------------------------------------------------------------------
// useNowTick — ticks every second for elapsed timers
// ---------------------------------------------------------------------------

function useNowTick(enabled: boolean): number {
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    if (!enabled) return;
    const id = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(id);
  }, [enabled]);
  return now;
}

// ---------------------------------------------------------------------------
// KanbanCard
// ---------------------------------------------------------------------------

function KanbanCard({ task, projectId }: { task: EnrichedTask; projectId: string }) {
  const badge = PRIORITY_BADGE[task.priority];
  const isRunning = task.status === "running";

  // For running tasks, we need live elapsed display
  useNowTick(isRunning);

  return (
    <Link
      to={`/projects/${encodeURIComponent(projectId)}/departments/${encodeURIComponent(task.department_id)}`}
      className="kanban-card"
      style={{ textDecoration: "none", color: "inherit" }}
    >
      <div className="kanban-card-header">
        <span className="kanban-card-title">{task.title}</span>
        {badge && (
          <span
            className="kanban-priority-badge"
            style={{ background: badge.color }}
          >
            {badge.label}
          </span>
        )}
      </div>
      <div className="kanban-card-meta">
        <span className="kanban-card-dept">{task.department_name}</span>
        <span className="kanban-card-agent">{task.agent_name}</span>
      </div>
      <div className="kanban-card-footer">
        {isRunning && task.started_at && (
          <span className="kanban-card-elapsed">
            {formatElapsed(task.started_at)}
          </span>
        )}
        {task.status === "completed" && task.result && (
          <span className="kanban-card-duration">
            {formatDuration(task.result.duration_sec)}
          </span>
        )}
        {task.retry_count > 0 && (
          <span className="kanban-card-retry">
            Retry {task.retry_count}/{task.max_retries}
          </span>
        )}
      </div>
    </Link>
  );
}

// ---------------------------------------------------------------------------
// KanbanColumn
// ---------------------------------------------------------------------------

function KanbanColumn({
  status,
  label,
  color,
  tasks,
  projectId,
  selectedIds,
  onToggleSelect,
  onSelectAll,
}: {
  status: TaskStatus;
  label: string;
  color: string;
  tasks: EnrichedTask[];
  projectId: string;
  selectedIds: Set<string>;
  onToggleSelect: (id: string) => void;
  onSelectAll: (ids: string[]) => void;
}) {
  const sorted = [...tasks].sort(
    (a, b) => PRIORITY_ORDER[a.priority] - PRIORITY_ORDER[b.priority],
  );

  const allSelected = tasks.length > 0 && tasks.every((t) => selectedIds.has(t.id));

  return (
    <div className="kanban-column">
      <div className="kanban-column-header" style={{ borderColor: color }}>
        <span className="kanban-column-title" style={{ color }}>{label}</span>
        <span className="kanban-column-count">{tasks.length}</span>
        {tasks.length > 0 ? (
          <button
            type="button"
            className="kanban-select-all"
            onClick={() =>
              allSelected
                ? onSelectAll([])
                : onSelectAll(tasks.map((t) => t.id))
            }
            title={allSelected ? "Deselect All" : "Select All"}
          >
            {allSelected ? "\u2611" : "\u2610"}
          </button>
        ) : null}
      </div>
      <div className="kanban-column-body">
        {sorted.map((task) => (
          <div key={task.id} style={{ display: "flex", alignItems: "flex-start", gap: "4px" }}>
            <input
              type="checkbox"
              checked={selectedIds.has(task.id)}
              onChange={() => onToggleSelect(task.id)}
              style={{ marginTop: "10px", flexShrink: 0 }}
            />
            <div style={{ flex: 1 }}>
              <KanbanCard task={task} projectId={projectId} />
            </div>
          </div>
        ))}
        {tasks.length === 0 && (
          <div className="kanban-empty">No tasks</div>
        )}
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------------
// ProjectKanbanPage
// ---------------------------------------------------------------------------

export function ProjectKanbanPage() {
  const { projectId } = useParams<{ projectId: string }>();
  const safeProjectId = projectId ?? "";
  const queryClient = useQueryClient();
  const [deptFilter, setDeptFilter] = useState<string>("");
  const [priorityFilter, setPriorityFilter] = useState<string>("");
  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set());
  const [batchLoading, setBatchLoading] = useState(false);

  usePageTitle("Kanban Board");

  // Fetch all tasks
  const tasksQuery = useQuery({
    queryKey: projectQueryKeys.kanban.tasks(safeProjectId),
    queryFn: () => listProjectTasks(safeProjectId),
    enabled: safeProjectId.length > 0,
    refetchInterval: 10_000,
  });

  // Fetch departments for filter dropdown
  const deptsQuery = useQuery({
    queryKey: projectQueryKeys.departments.all(safeProjectId),
    queryFn: () => listDepartments(safeProjectId),
    enabled: safeProjectId.length > 0,
  });

  // WebSocket for real-time updates
  const handleWsEvent = useCallback(
    (event: WsEvent) => {
      if (
        event.type === "task:started" ||
        event.type === "task:completed" ||
        event.type === "task:failed" ||
        event.type === "task:retrying" ||
        event.type === "task:waiting_for_input" ||
        event.type === "task:resumed"
      ) {
        void queryClient.invalidateQueries({
          queryKey: projectQueryKeys.kanban.tasks(safeProjectId),
        });
      }
    },
    [queryClient, safeProjectId],
  );

  useProjectWebSocket(safeProjectId, { onEvent: handleWsEvent });

  const hasRunning = tasksQuery.data?.some((t) => t.status === "running") ?? false;
  useNowTick(hasRunning);

  function toggleSelect(id: string) {
    setSelectedIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  }

  function selectColumnAll(ids: string[]) {
    setSelectedIds((prev) => {
      const next = new Set(prev);
      if (ids.length === 0) {
        // deselect: remove ids from the column that are selected
        return next;
      }
      for (const id of ids) next.add(id);
      return next;
    });
  }

  async function batchCancel() {
    setBatchLoading(true);
    try {
      const tasks = tasksQuery.data ?? [];
      const cancellable = tasks.filter(
        (t) => selectedIds.has(t.id) && (t.status === "queued" || t.status === "running"),
      );
      await Promise.all(
        cancellable.map((t) => cancelTask(safeProjectId, t.department_id, t.id)),
      );
      setSelectedIds(new Set());
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.kanban.tasks(safeProjectId),
      });
    } finally {
      setBatchLoading(false);
    }
  }

  async function batchRetry() {
    setBatchLoading(true);
    try {
      const tasks = tasksQuery.data ?? [];
      const retryable = tasks.filter(
        (t) => selectedIds.has(t.id) && t.status === "failed",
      );
      await Promise.all(
        retryable.map((t) => retryTask(safeProjectId, t.department_id, t.id)),
      );
      setSelectedIds(new Set());
      void queryClient.invalidateQueries({
        queryKey: projectQueryKeys.kanban.tasks(safeProjectId),
      });
    } finally {
      setBatchLoading(false);
    }
  }

  if (!safeProjectId) {
    return (
      <PageShell title="Kanban Board">
        <p>Invalid project ID.</p>
      </PageShell>
    );
  }

  if (tasksQuery.isPending) {
    return (
      <PageShell title="Kanban Board">
        <p>Loading tasks...</p>
      </PageShell>
    );
  }

  if (tasksQuery.isError) {
    return (
      <PageShell title="Kanban Board">
        <p style={{ color: "var(--md-sys-color-error, red)" }}>
          Failed to load tasks.
        </p>
      </PageShell>
    );
  }

  const allTasks = tasksQuery.data ?? [];
  const filteredTasks = allTasks
    .filter((t) => !deptFilter || t.department_id === deptFilter)
    .filter((t) => !priorityFilter || t.priority === priorityFilter);

  const departments = deptsQuery.data ?? [];

  // Status counts for filter display
  const statusCounts: Record<string, number> = {};
  for (const t of filteredTasks) {
    statusCounts[t.status] = (statusCounts[t.status] ?? 0) + 1;
  }

  return (
    <PageShell
      title="Kanban Board"
      actions={
        <div style={{ display: "flex", gap: "8px", alignItems: "center", flexWrap: "wrap" }}>
          <Link
            to={`/projects/${encodeURIComponent(safeProjectId)}`}
            className="button secondary"
            style={{ textDecoration: "none" }}
          >
            Back to Project
          </Link>
          <select
            className="kanban-dept-filter"
            value={deptFilter}
            onChange={(e) => setDeptFilter(e.target.value)}
          >
            <option value="">All Departments</option>
            {departments.map((d) => (
              <option key={d.id} value={d.id}>
                {d.name}
              </option>
            ))}
          </select>
          <select
            className="kanban-dept-filter"
            value={priorityFilter}
            onChange={(e) => setPriorityFilter(e.target.value)}
          >
            <option value="">All Priorities</option>
            <option value="critical">Critical</option>
            <option value="high">High</option>
            <option value="normal">Normal</option>
            <option value="low">Low</option>
          </select>
          {selectedIds.size > 0 ? (
            <>
              <span style={{ fontSize: "0.8125rem", color: "var(--ac-ref-color-slate400, #94a3b8)" }}>
                {String(selectedIds.size)} selected
              </span>
              <button
                type="button"
                className="button danger small"
                disabled={batchLoading}
                onClick={() => void batchCancel()}
              >
                Cancel Selected
              </button>
              <button
                type="button"
                className="button small"
                disabled={batchLoading}
                onClick={() => void batchRetry()}
              >
                Retry Failed
              </button>
            </>
          ) : null}
        </div>
      }
    >
      <div className="kanban-board">
        {KANBAN_COLUMNS.map(({ status, label, color }) => (
          <KanbanColumn
            key={status}
            status={status}
            label={`${label} (${String(statusCounts[status] ?? 0)})`}
            color={color}
            tasks={filteredTasks.filter((t) => t.status === status)}
            projectId={safeProjectId}
            selectedIds={selectedIds}
            onToggleSelect={toggleSelect}
            onSelectAll={selectColumnAll}
          />
        ))}
      </div>
    </PageShell>
  );
}
