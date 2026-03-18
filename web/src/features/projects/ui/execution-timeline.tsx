import { useState } from "react";
import { useQuery } from "@tanstack/react-query";

import { listExecutionHistory } from "@/shared/api/project-api";
import { projectQueryKeys } from "@/shared/api/project-query-keys";
import type { EnrichedTask, TaskStatus } from "@/shared/types/project-types";

const STATUS_ICONS: Record<TaskStatus, { icon: string; color: string }> = {
  completed: { icon: "\u2713", color: "#4caf50" },
  failed: { icon: "\u2717", color: "#f44336" },
  cancelled: { icon: "\u2014", color: "#ff9800" },
  queued: { icon: "\u25CB", color: "#9e9e9e" },
  running: { icon: "\u25CF", color: "#2196f3" },
  waiting_for_input: { icon: "\u2753", color: "#e040fb" },
  blocked: { icon: "\u26D4", color: "#f59e0b" },
};

function formatRelativeTime(iso: string): string {
  const diff = Math.floor((Date.now() - new Date(iso).getTime()) / 1000);
  if (diff < 60) return `${String(diff)}s ago`;
  if (diff < 3600) return `${String(Math.floor(diff / 60))}m ago`;
  if (diff < 86400) return `${String(Math.floor(diff / 3600))}h ago`;
  return `${String(Math.floor(diff / 86400))}d ago`;
}

function formatDuration(sec: number): string {
  if (sec < 60) return `${String(sec)}s`;
  const min = Math.floor(sec / 60);
  const rem = sec % 60;
  return rem > 0 ? `${String(min)}m ${String(rem)}s` : `${String(min)}m`;
}

export function ExecutionTimeline({ projectId }: { projectId: string }) {
  const [expanded, setExpanded] = useState(true);

  const historyQuery = useQuery({
    queryKey: projectQueryKeys.execution.history(projectId),
    queryFn: () => listExecutionHistory(projectId, 20),
    enabled: projectId.length > 0,
    staleTime: 15_000,
  });

  const history: EnrichedTask[] = historyQuery.data ?? [];

  if (history.length === 0) {
    return null;
  }

  return (
    <section className="section-card" style={{ marginBottom: "16px" }}>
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
          Execution History ({String(history.length)})
        </h3>
        <span style={{ fontSize: "12px", color: "var(--ac-ref-color-slate400, #94a3b8)" }}>
          {expanded ? "Collapse" : "Expand"}
        </span>
      </div>

      {expanded ? (
        <div
          style={{
            display: "flex",
            flexDirection: "column",
            gap: "8px",
          }}
        >
          {history.map((item) => {
            const statusInfo = STATUS_ICONS[item.status] ?? STATUS_ICONS.queued;
            return (
              <div
                key={item.id}
                style={{
                  display: "flex",
                  alignItems: "center",
                  gap: "10px",
                  fontSize: "13px",
                  padding: "6px 0",
                  borderBottom: "1px solid var(--ac-ref-color-slate800, #1e293b)",
                }}
              >
                <span style={{ color: statusInfo.color, fontWeight: 700, width: "16px", textAlign: "center" }}>
                  {statusInfo.icon}
                </span>
                <div style={{ flex: 1, minWidth: 0 }}>
                  <div style={{ overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap", fontWeight: 500 }}>
                    {item.title}
                  </div>
                  <div style={{ fontSize: "11px", color: "var(--ac-ref-color-slate400, #94a3b8)" }}>
                    {item.department_name} &middot; {item.agent_name}
                  </div>
                </div>
                {item.result?.duration_sec != null ? (
                  <span style={{ fontSize: "11px", color: "var(--ac-ref-color-slate400, #94a3b8)", flexShrink: 0 }}>
                    {formatDuration(item.result.duration_sec)}
                  </span>
                ) : null}
                {item.completed_at ? (
                  <span style={{ fontSize: "11px", color: "var(--ac-ref-color-slate400, #94a3b8)", flexShrink: 0 }}>
                    {formatRelativeTime(item.completed_at)}
                  </span>
                ) : null}
              </div>
            );
          })}
        </div>
      ) : null}
    </section>
  );
}
