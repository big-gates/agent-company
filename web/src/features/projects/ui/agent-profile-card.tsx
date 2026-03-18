import { useQuery } from "@tanstack/react-query";
import { getAgentProfile } from "@/shared/api/project-api";
import { projectQueryKeys } from "@/shared/api/project-query-keys";
import type { AgentProfile } from "@/shared/types/project-types";

interface AgentProfileCardProps {
  projectId: string;
  deptId: string;
  agentId: string;
}

export function AgentProfileCard({ projectId, deptId, agentId }: AgentProfileCardProps) {
  const { data: profile, isLoading } = useQuery({
    queryKey: projectQueryKeys.agentProfile.detail(projectId, deptId, agentId),
    queryFn: () => getAgentProfile(projectId, deptId, agentId),
  });

  if (isLoading) {
    return <div style={{ padding: "1rem", color: "var(--md-sys-color-on-surface-variant)" }}>Loading profile...</div>;
  }

  if (!profile) {
    return <div style={{ padding: "1rem", color: "var(--md-sys-color-on-surface-variant)" }}>No profile data yet.</div>;
  }

  const categories = Object.entries(profile.success_rate_by_category);
  const overallPct = Math.round(profile.overall_success_rate * 100);

  return (
    <div style={{ padding: "1rem", border: "1px solid var(--md-sys-color-outline-variant)", borderRadius: "0.75rem" }}>
      <div style={{ display: "flex", alignItems: "center", gap: "1rem", marginBottom: "1rem" }}>
        <div style={{
          width: "3.5rem", height: "3.5rem", borderRadius: "50%",
          display: "flex", alignItems: "center", justifyContent: "center",
          fontSize: "1rem", fontWeight: 700,
          backgroundColor: overallPct >= 80 ? "#dcfce7" : overallPct >= 50 ? "#fef9c3" : "#fce7e7",
          color: overallPct >= 80 ? "#166534" : overallPct >= 50 ? "#854d0e" : "#991b1b",
        }}>
          {overallPct}%
        </div>
        <div>
          <div style={{ fontWeight: 600, fontSize: "0.875rem" }}>Overall Success Rate</div>
          <div style={{ fontSize: "0.75rem", color: "var(--md-sys-color-on-surface-variant)" }}>
            {Object.values(profile.total_tasks_by_category).reduce((a, b) => a + b, 0)} total tasks
          </div>
        </div>
      </div>

      {categories.length > 0 && (
        <div style={{ marginBottom: "1rem" }}>
          <div style={{ fontWeight: 600, fontSize: "0.8125rem", marginBottom: "0.5rem" }}>By Category</div>
          {categories.map(([cat, rate]) => {
            const pct = Math.round(rate * 100);
            const count = profile.total_tasks_by_category[cat] ?? 0;
            return (
              <div key={cat} style={{ marginBottom: "0.375rem" }}>
                <div style={{ display: "flex", justifyContent: "space-between", fontSize: "0.75rem", marginBottom: "0.125rem" }}>
                  <span>{cat}</span>
                  <span>{pct}% ({count} tasks)</span>
                </div>
                <div style={{ height: "0.375rem", borderRadius: "0.1875rem", backgroundColor: "var(--md-sys-color-surface-variant)" }}>
                  <div style={{ height: "100%", borderRadius: "0.1875rem", width: `${pct}%`, backgroundColor: pct >= 80 ? "#10b981" : pct >= 50 ? "#eab308" : "#ef4444" }} />
                </div>
              </div>
            );
          })}
        </div>
      )}

      {profile.strengths.length > 0 && (
        <div style={{ marginBottom: "0.5rem" }}>
          <span style={{ fontSize: "0.75rem", fontWeight: 600, color: "#10b981" }}>Strengths: </span>
          <span style={{ fontSize: "0.75rem" }}>{profile.strengths.join(", ")}</span>
        </div>
      )}
      {profile.weaknesses.length > 0 && (
        <div>
          <span style={{ fontSize: "0.75rem", fontWeight: 600, color: "#ef4444" }}>Weaknesses: </span>
          <span style={{ fontSize: "0.75rem" }}>{profile.weaknesses.join(", ")}</span>
        </div>
      )}
    </div>
  );
}
