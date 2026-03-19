import { useQuery } from "@tanstack/react-query";
import { getDepartmentWorkload } from "@/shared/api/project-api";
import { projectQueryKeys } from "@/shared/api/project-query-keys";
import type { AgentWorkloadEntry } from "@/shared/types/project-types";

interface AgentWorkloadPanelProps {
  projectId: string;
  departments: { id: string; name: string }[];
}

export function AgentWorkloadPanel({
  projectId,
  departments,
}: AgentWorkloadPanelProps) {
  // Fetch workload for first department (expandable later)
  const firstDept = departments[0];

  if (!firstDept) {
    return (
      <div style={{ padding: 16, color: "#6b7280", fontSize: 13 }}>
        No departments to show workload for.
      </div>
    );
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: 12 }}>
      {departments.map((dept) => (
        <DepartmentWorkload
          key={dept.id}
          projectId={projectId}
          deptId={dept.id}
          deptName={dept.name}
        />
      ))}
    </div>
  );
}

function DepartmentWorkload({
  projectId,
  deptId,
  deptName,
}: {
  projectId: string;
  deptId: string;
  deptName: string;
}) {
  const workloadQuery = useQuery({
    queryKey: projectQueryKeys.workload.department(projectId, deptId),
    queryFn: () => getDepartmentWorkload(projectId, deptId),
    refetchInterval: 10_000,
  });

  const agents: AgentWorkloadEntry[] = workloadQuery.data?.agents ?? [];

  if (workloadQuery.isLoading) {
    return <div style={{ fontSize: 12, color: "#9ca3af" }}>Loading {deptName}...</div>;
  }

  if (agents.length === 0) {
    return null;
  }

  const maxQueue = Math.max(1, ...agents.map((a) => a.queue_depth));

  return (
    <div>
      <div style={{ fontSize: 13, fontWeight: 600, marginBottom: 6 }}>
        {deptName}
      </div>
      <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
        {agents.map((agent) => (
          <div
            key={agent.agent_id}
            style={{
              display: "flex",
              alignItems: "center",
              gap: 8,
              fontSize: 12,
            }}
          >
            <span
              style={{
                width: 8,
                height: 8,
                borderRadius: "50%",
                background: agent.is_busy ? "#f59e0b" : "#22c55e",
                flexShrink: 0,
              }}
            />
            <span style={{ minWidth: 100, fontWeight: 500 }}>
              {agent.agent_name}
            </span>
            <div
              style={{
                flex: 1,
                height: 14,
                background: "#f3f4f6",
                borderRadius: 4,
                overflow: "hidden",
                position: "relative",
              }}
            >
              <div
                style={{
                  height: "100%",
                  width: `${(agent.queue_depth / maxQueue) * 100}%`,
                  background: agent.queue_depth > 0 ? "#3b82f6" : "#e5e7eb",
                  borderRadius: 4,
                  transition: "width 0.3s",
                }}
              />
            </div>
            <span style={{ minWidth: 40, textAlign: "right", color: "#6b7280" }}>
              Q:{agent.queue_depth}
            </span>
            <span style={{ minWidth: 55, textAlign: "right", color: "#6b7280" }}>
              {(agent.success_rate * 100).toFixed(0)}%
            </span>
          </div>
        ))}
      </div>
    </div>
  );
}
