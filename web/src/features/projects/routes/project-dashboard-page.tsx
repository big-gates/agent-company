import { useQuery } from "@tanstack/react-query";
import { useParams, Link } from "react-router-dom";

import { getDashboardSummary, listProposals } from "@/shared/api/project-api";
import { projectQueryKeys } from "@/shared/api/project-query-keys";
import type {
  AgentOverview,
  DepartmentCategory,
  DepartmentOverview,
} from "@/shared/types/project-types";
import { PageShell } from "@/shared/ui/components/page-shell";
import { usePageTitle } from "@/shared/ui/hooks/use-page-title";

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

interface AgentDotProps {
  agent: AgentOverview;
}

function AgentDot({ agent }: AgentDotProps) {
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

interface DepartmentCardProps {
  projectId: string;
  department: DepartmentOverview;
}

function DepartmentCard({ projectId, department }: DepartmentCardProps) {
  const workingAgents = department.agents.filter(
    (a) => a.status === "working",
  );
  const currentTask =
    workingAgents.length > 0 ? workingAgents[0]?.current_task : null;

  return (
    <Link
      to={`/projects/${encodeURIComponent(projectId)}/departments/${encodeURIComponent(department.id)}`}
      className="section-card"
      style={{
        display: "block",
        textDecoration: "none",
        color: "inherit",
        border: "1px solid var(--md-sys-color-outline-variant, #ccc)",
        borderRadius: "12px",
        padding: "16px",
        background: "var(--md-sys-color-surface, #fff)",
      }}
    >
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          marginBottom: "8px",
        }}
      >
        <h3 style={{ margin: 0 }}>{department.name}</h3>
        <span
          style={{
            fontSize: "0.75rem",
            padding: "2px 8px",
            borderRadius: "8px",
            background: "var(--md-sys-color-secondary-container, #e8e0f0)",
            color: "var(--md-sys-color-on-secondary-container, #333)",
          }}
        >
          {formatCategory(department.category)}
        </span>
      </div>

      <div style={{ marginBottom: "8px" }}>
        {department.agents.length > 0 ? (
          <div
            style={{
              display: "flex",
              alignItems: "center",
              flexWrap: "wrap",
              gap: "2px",
            }}
          >
            {department.agents.map((agent) => (
              <AgentDot key={agent.id} agent={agent} />
            ))}
            <span
              style={{
                fontSize: "0.75rem",
                marginLeft: "4px",
                color: "var(--md-sys-color-on-surface-variant, #666)",
              }}
            >
              {String(department.agents.length)} agent
              {department.agents.length !== 1 ? "s" : ""}
            </span>
          </div>
        ) : (
          <span
            style={{
              fontSize: "0.75rem",
              color: "var(--md-sys-color-on-surface-variant, #999)",
            }}
          >
            No agents
          </span>
        )}
      </div>

      {currentTask ? (
        <p
          style={{
            margin: 0,
            fontSize: "0.8125rem",
            color: "var(--md-sys-color-on-surface-variant, #666)",
            overflow: "hidden",
            textOverflow: "ellipsis",
            whiteSpace: "nowrap",
          }}
        >
          Current: {currentTask}
        </p>
      ) : null}
    </Link>
  );
}

export function ProjectDashboardPage() {
  const { projectId } = useParams<{ projectId: string }>();
  const safeProjectId = projectId ?? "";

  usePageTitle("Project Dashboard");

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

  return (
    <PageShell
      title={summary.project.name}
      description={`Active tasks: ${String(summary.active_tasks)} | Completed today: ${String(summary.completed_tasks_today)}`}
      actions={
        <div style={{ display: "flex", gap: "8px" }}>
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
      <section>
        {summary.departments.length === 0 ? (
          <div
            className="section-card"
            style={{ textAlign: "center", padding: "40px 20px" }}
          >
            <p>No departments yet. Add departments to get started.</p>
          </div>
        ) : (
          <div
            style={{
              display: "grid",
              gridTemplateColumns: "repeat(auto-fill, minmax(280px, 1fr))",
              gap: "16px",
            }}
          >
            {summary.departments.map((dept) => (
              <DepartmentCard
                key={dept.id}
                projectId={safeProjectId}
                department={dept}
              />
            ))}
          </div>
        )}
      </section>
    </PageShell>
  );
}
