import { useQuery } from "@tanstack/react-query";
import { getTaskTimeline } from "@/shared/api/project-api";
import { projectQueryKeys } from "@/shared/api/project-query-keys";
import type { TimelineEvent } from "@/shared/types/project-types";

interface TaskTimelineProps {
  projectId: string;
  deptId: string;
  taskId: string;
}

const EVENT_COLORS: Record<string, string> = {
  task_created: "#6366f1",
  task_queued: "#8b5cf6",
  task_blocked: "#f59e0b",
  task_unblocked: "#10b981",
  task_started: "#3b82f6",
  question_asked: "#f97316",
  question_answered: "#22c55e",
  question_auto_resolved: "#14b8a6",
  task_completed: "#10b981",
  task_failed: "#ef4444",
  task_cancelled: "#6b7280",
  retry_started: "#eab308",
};

const EVENT_LABELS: Record<string, string> = {
  task_created: "Created",
  task_queued: "Queued",
  task_blocked: "Blocked",
  task_unblocked: "Unblocked",
  task_started: "Started",
  question_asked: "Question",
  question_answered: "Answered",
  question_auto_resolved: "Auto-resolved",
  task_completed: "Completed",
  task_failed: "Failed",
  task_cancelled: "Cancelled",
  retry_started: "Retry",
};

export function TaskTimeline({ projectId, deptId, taskId }: TaskTimelineProps) {
  const { data: events = [], isLoading } = useQuery({
    queryKey: projectQueryKeys.timeline.detail(projectId, deptId, taskId),
    queryFn: () => getTaskTimeline(projectId, deptId, taskId),
    refetchInterval: 5000,
  });

  if (isLoading) {
    return <div style={{ padding: "1rem", color: "var(--md-sys-color-on-surface-variant)" }}>Loading timeline...</div>;
  }

  if (events.length === 0) {
    return <div style={{ padding: "1rem", color: "var(--md-sys-color-on-surface-variant)" }}>No timeline events yet.</div>;
  }

  return (
    <div style={{ padding: "0.5rem 0" }}>
      {events.map((event, i) => {
        const color = EVENT_COLORS[event.event_type] ?? "#6b7280";
        const label = EVENT_LABELS[event.event_type] ?? event.event_type;
        const time = new Date(event.timestamp).toLocaleTimeString();
        return (
          <div key={i} style={{ display: "flex", gap: "0.75rem", marginBottom: "0.5rem", alignItems: "flex-start" }}>
            <div style={{ minWidth: "5rem", fontSize: "0.75rem", color: "var(--md-sys-color-on-surface-variant)", paddingTop: "0.125rem", textAlign: "right" }}>
              {time}
            </div>
            <div style={{ display: "flex", flexDirection: "column", alignItems: "center", minWidth: "1.25rem" }}>
              <div style={{ width: "0.75rem", height: "0.75rem", borderRadius: "50%", backgroundColor: color, flexShrink: 0 }} />
              {i < events.length - 1 && (
                <div style={{ width: "2px", flexGrow: 1, minHeight: "1.5rem", backgroundColor: "var(--md-sys-color-outline-variant)" }} />
              )}
            </div>
            <div style={{ flex: 1, paddingBottom: "0.5rem" }}>
              <div style={{ fontWeight: 600, fontSize: "0.8125rem", color }}>{label}</div>
              <div style={{ fontSize: "0.75rem", color: "var(--md-sys-color-on-surface-variant)" }}>{event.detail}</div>
            </div>
          </div>
        );
      })}
    </div>
  );
}
