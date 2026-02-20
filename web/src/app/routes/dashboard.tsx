import { useLoaderData } from "react-router-dom";

import { listAgents } from "@/features/agent-management/api/agents-api";
import { listCommunicationLogs } from "@/features/communication-log/api/logs-api";
import { listGoalCards } from "@/features/goal-board/api/goals-api";
import { RuntimeControlPanel } from "@/features/runtime-control/ui/runtime-control-panel";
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

  return (
    <PageShell
      title="운영 대시보드"
      description="현재 에이전트 운영 현황과 목표 진행 상태를 한눈에 확인합니다."
    >
      <RuntimeControlPanel />

      <section className="stats-grid">
        <article className="stat-card">
          <h3>등록 에이전트</h3>
          <p>{summary.agentCount}</p>
        </article>
        <article className="stat-card">
          <h3>목표 카드</h3>
          <p>{summary.goalCount}</p>
        </article>
        <article className="stat-card">
          <h3>차단 목표</h3>
          <p>{summary.blockedGoalCount}</p>
        </article>
        <article className="stat-card">
          <h3>로그 이벤트</h3>
          <p>{summary.logCount}</p>
        </article>
      </section>
    </PageShell>
  );
}
