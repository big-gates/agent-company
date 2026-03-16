import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useParams, Link } from "react-router-dom";
import { useState, useCallback, useEffect, useRef } from "react";

import { listProjectTasks, listDepartments } from "@/shared/api/project-api";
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
}: {
  status: TaskStatus;
  label: string;
  color: string;
  tasks: EnrichedTask[];
  projectId: string;
}) {
  const sorted = [...tasks].sort(
    (a, b) => PRIORITY_ORDER[a.priority] - PRIORITY_ORDER[b.priority],
  );

  return (
    <div className="kanban-column">
      <div className="kanban-column-header" style={{ borderColor: color }}>
        <span className="kanban-column-title" style={{ color }}>{label}</span>
        <span className="kanban-column-count">{tasks.length}</span>
      </div>
      <div className="kanban-column-body">
        {sorted.map((task) => (
          <KanbanCard key={task.id} task={task} projectId={projectId} />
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
        event.type === "task:retrying"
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
  const filteredTasks = deptFilter
    ? allTasks.filter((t) => t.department_id === deptFilter)
    : allTasks;

  const departments = deptsQuery.data ?? [];

  return (
    <PageShell
      title="Kanban Board"
      actions={
        <div style={{ display: "flex", gap: "8px", alignItems: "center" }}>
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
        </div>
      }
    >
      <div className="kanban-board">
        {KANBAN_COLUMNS.map(({ status, label, color }) => (
          <KanbanColumn
            key={status}
            status={status}
            label={label}
            color={color}
            tasks={filteredTasks.filter((t) => t.status === status)}
            projectId={safeProjectId}
          />
        ))}
      </div>
    </PageShell>
  );
}
