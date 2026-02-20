import { useMemo, useState } from "react";
import { useLoaderData } from "react-router-dom";
import { useQuery } from "@tanstack/react-query";

import { listAgents } from "@/features/agent-management/api/agents-api";
import { AgentCharacterCard } from "@/features/agent-management/ui/agent-character-card";
import { AgentCreateForm } from "@/features/agent-management/ui/agent-create-form";
import { AgentTerminal } from "@/features/agent-management/ui/agent-terminal";
import { listCommunicationLogs } from "@/features/communication-log/api/logs-api";
import { listGoalCards } from "@/features/goal-board/api/goals-api";
import { getRuntimeStatus } from "@/features/runtime-control/api/runtime-api";
import { RuntimeControlPanel } from "@/features/runtime-control/ui/runtime-control-panel";
import { useRuntimeControlStore } from "@/features/runtime-control/store/runtime-control-store";
import { queryKeys } from "@/shared/api/query-keys";
import { PageShell } from "@/shared/ui/components/page-shell";
import { usePageTitle } from "@/shared/ui/hooks/use-page-title";

export async function dashboardLoader() {
  const [agents, logs, goals] = await Promise.all([
    listAgents(),
    listCommunicationLogs(),
    listGoalCards(),
  ]);

  return {
    agentCount: agents.length,
    logCount: logs.length,
    goalCount: goals.length,
    blockedGoalCount: goals.filter((goal) => goal.status === "blocked").length,
  };
}

export function DashboardPage() {
  usePageTitle("대시보드");
  const summary = useLoaderData() as Awaited<ReturnType<typeof dashboardLoader>>;
  const [isAddPanelOpen, setAddPanelOpen] = useState(false);

  const { workdir } = useRuntimeControlStore();
  const normalizedWorkdir = workdir.trim();

  const agentsQuery = useQuery({
    queryKey: queryKeys.agents.list(),
    queryFn: listAgents,
  });

  const runtimeStatusQuery = useQuery({
    queryKey: queryKeys.runtime.status(normalizedWorkdir),
    queryFn: () => getRuntimeStatus(normalizedWorkdir),
    enabled: normalizedWorkdir.length > 0,
  });

  const agentEventsMap = useMemo(() => {
    const events = runtimeStatusQuery.data?.events ?? [];
    const map: Record<string, (typeof events)[number]> = {};

    [...events].reverse().forEach((event) => {
      if (!map[event.agent]) {
        map[event.agent] = event;
      }
    });

    return map;
  }, [runtimeStatusQuery.data?.events]);

  const recentActivities = useMemo(() => {
    return (runtimeStatusQuery.data?.events ?? []).slice(-8).reverse();
  }, [runtimeStatusQuery.data?.events]);

  return (
    <PageShell
      title="운영 대시보드"
      description="현재 에이전트 운영 현황과 목표 진행 상태를 한눈에 확인합니다."
      actions={
        <button
          className="button"
          onClick={() => setAddPanelOpen(!isAddPanelOpen)}
        >
          {isAddPanelOpen ? "닫기" : "에이전트 추가"}
        </button>
      }
    >
      <AgentTerminal />

      {isAddPanelOpen && (
        <section className="section-card">
          <AgentCreateForm onSuccess={() => setAddPanelOpen(false)} />
        </section>
      )}

      <div className="dashboard-main-grid">
        <div className="dashboard-left-col">
          <section className="dashboard-agents-section">
            <div className="runtime-header">
              <h3>에이전트 캐릭터 및 실시간 상태</h3>
              <span className="badge">총 {agentsQuery.data?.length ?? 0}명</span>
            </div>

            {agentsQuery.isPending ? (
              <p>에이전트를 불러오는 중...</p>
            ) : (
              <div className="agent-character-grid">
                {agentsQuery.data?.map((agent) => (
                  <AgentCharacterCard
                    key={agent.id}
                    agent={agent}
                    latestEvent={agentEventsMap[agent.roleName]}
                  />
                ))}
                {agentsQuery.data?.length === 0 && (
                  <p>등록된 에이전트가 없습니다. 새로운 에이전트를 추가해보세요!</p>
                )}
              </div>
            )}
          </section>

          <RuntimeControlPanel />
        </div>

        <aside className="dashboard-activity-sidebar">
          <section className="section-card">
            <h3 className="sidebar-section-title">최근 활동 피드</h3>
            {recentActivities.length === 0 ? (
              <p className="empty-activity-text">활동 로그가 없습니다.</p>
            ) : (
              <div className="mini-activity-feed">
                {recentActivities.map((event, idx) => (
                  <div key={`${event.timestamp}-${idx}`} className="mini-activity-item">
                    <div className="mini-activity-header">
                      <strong className="mini-activity-agent">{event.agent}</strong>
                      <span className="mini-activity-time">
                        {new Date(event.timestamp).toLocaleTimeString([], {
                          hour: "2-digit",
                          minute: "2-digit",
                          second: "2-digit",
                        })}
                      </span>
                    </div>
                    <p className="mini-activity-message">{event.message}</p>
                  </div>
                ))}
              </div>
            )}
          </section>

          <section className="stats-grid sidebar-stats">
            <article className="stat-card">
              <h3>등록 에이전트</h3>
              <p>{agentsQuery.data?.length ?? summary.agentCount}</p>
            </article>
            <article className="stat-card">
              <h3>목표 카드</h3>
              <p>{summary.goalCount}</p>
            </article>
            <article className="stat-card">
              <h3>차단 목표</h3>
              <p>{summary.blockedGoalCount}</p>
            </article>
          </section>
        </aside>
      </div>
    </PageShell>
  );
}
