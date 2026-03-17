import { useQuery } from "@tanstack/react-query";

import { listSharedContexts, listProposals, listDepartments } from "@/shared/api/project-api";
import { projectQueryKeys } from "@/shared/api/project-query-keys";
import type { Proposal, SharedContext, Department } from "@/shared/types/project-types";

interface TimelineEvent {
  id: string;
  type: "context" | "proposal";
  timestamp: string;
  title: string;
  sourceDeptId: string;
  targetDeptIds: string[];
  detail: string;
  impact?: string;
  status?: string;
}

const TYPE_COLORS: Record<string, string> = {
  context: "#06b6d4",
  proposal: "#f59e0b",
};

const IMPACT_COLORS: Record<string, string> = {
  critical: "#f44336",
  high: "#ff9800",
  medium: "#2196f3",
  low: "#9e9e9e",
};

function formatTime(iso: string): string {
  try {
    const d = new Date(iso);
    return d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
  } catch {
    return iso;
  }
}

function formatDate(iso: string): string {
  try {
    return new Date(iso).toLocaleDateString();
  } catch {
    return iso;
  }
}

export function CollaborationFlow({ projectId }: { projectId: string }) {
  const contextsQuery = useQuery({
    queryKey: projectQueryKeys.contexts.all(projectId),
    queryFn: () => listSharedContexts(projectId),
    enabled: projectId.length > 0,
    staleTime: 30_000,
  });

  const proposalsQuery = useQuery({
    queryKey: projectQueryKeys.proposals.all(projectId),
    queryFn: () => listProposals(projectId),
    enabled: projectId.length > 0,
    staleTime: 30_000,
  });

  const deptsQuery = useQuery({
    queryKey: projectQueryKeys.departments.all(projectId),
    queryFn: () => listDepartments(projectId),
    enabled: projectId.length > 0,
  });

  const departments: Department[] = deptsQuery.data ?? [];
  const deptMap = new Map(departments.map((d) => [d.id, d.name]));

  const contexts: SharedContext[] = contextsQuery.data ?? [];
  const proposals: Proposal[] = proposalsQuery.data ?? [];

  // Build unified timeline
  const events: TimelineEvent[] = [];

  for (const ctx of contexts) {
    events.push({
      id: `ctx-${ctx.id}`,
      type: "context",
      timestamp: ctx.created_at,
      title: ctx.title,
      sourceDeptId: ctx.source_department_id,
      targetDeptIds: ctx.consumed_by,
      detail: typeof ctx.context_type === "string"
        ? ctx.context_type.replace(/_/g, " ")
        : ctx.context_type.custom,
    });
  }

  for (const p of proposals) {
    events.push({
      id: `prop-${p.id}`,
      type: "proposal",
      timestamp: p.created_at,
      title: p.title,
      sourceDeptId: p.source_department_id,
      targetDeptIds: p.target_department_ids,
      detail: p.reason,
      impact: p.estimated_impact,
      status: p.status,
    });
  }

  // Sort by time descending
  events.sort(
    (a, b) => new Date(b.timestamp).getTime() - new Date(a.timestamp).getTime(),
  );

  const displayed = events.slice(0, 30);

  if (displayed.length === 0) {
    return null;
  }

  // Group by date
  const grouped = new Map<string, TimelineEvent[]>();
  for (const ev of displayed) {
    const dateKey = formatDate(ev.timestamp);
    const existing = grouped.get(dateKey);
    if (existing) {
      existing.push(ev);
    } else {
      grouped.set(dateKey, [ev]);
    }
  }

  const deptName = (id: string) => deptMap.get(id) ?? id.slice(0, 8) + "...";

  return (
    <section className="section-card collab-flow" style={{ marginBottom: "16px" }}>
      <h3 style={{ margin: "0 0 16px 0" }}>Collaboration Flow</h3>

      <div className="collab-timeline">
        {Array.from(grouped.entries()).map(([date, dayEvents]) => (
          <div key={date} className="collab-day-group">
            <div className="collab-day-label">{date}</div>
            {dayEvents.map((ev) => (
              <div key={ev.id} className="collab-event">
                <div className="collab-event-marker">
                  <span
                    className="collab-event-dot"
                    style={{ backgroundColor: TYPE_COLORS[ev.type] }}
                  />
                  <span className="collab-event-line" />
                </div>
                <div className="collab-event-content">
                  <div className="collab-event-header">
                    <span
                      className="collab-event-type"
                      style={{
                        backgroundColor: TYPE_COLORS[ev.type],
                      }}
                    >
                      {ev.type === "context" ? "Context" : "Proposal"}
                    </span>
                    {ev.impact ? (
                      <span
                        className="collab-event-impact"
                        style={{
                          color: IMPACT_COLORS[ev.impact] ?? "#9e9e9e",
                        }}
                      >
                        {ev.impact}
                      </span>
                    ) : null}
                    {ev.status && ev.status !== "pending" ? (
                      <span
                        className="collab-event-status"
                        data-status={ev.status}
                      >
                        {ev.status}
                      </span>
                    ) : null}
                    <span className="collab-event-time">
                      {formatTime(ev.timestamp)}
                    </span>
                  </div>
                  <div className="collab-event-title">{ev.title}</div>
                  <div className="collab-event-flow">
                    <span className="collab-dept-chip source">
                      {deptName(ev.sourceDeptId)}
                    </span>
                    <span className="collab-arrow">{"\u2192"}</span>
                    {ev.targetDeptIds.length > 0 ? (
                      ev.targetDeptIds.map((id) => (
                        <span key={id} className="collab-dept-chip target">
                          {deptName(id)}
                        </span>
                      ))
                    ) : (
                      <span className="collab-dept-chip target">All</span>
                    )}
                  </div>
                  {ev.detail ? (
                    <div className="collab-event-detail">{ev.detail}</div>
                  ) : null}
                </div>
              </div>
            ))}
          </div>
        ))}
      </div>
    </section>
  );
}
