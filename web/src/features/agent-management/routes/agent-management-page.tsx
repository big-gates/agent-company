import { useQuery } from "@tanstack/react-query";

import { listAgents } from "@/features/agent-management/api/agents-api";
import { useAgentEditorStore } from "@/features/agent-management/store/agent-editor-store";
import { AgentCreateForm } from "@/features/agent-management/ui/agent-create-form";
import { queryKeys } from "@/shared/api/query-keys";
import { PageShell } from "@/shared/ui/components/page-shell";
import { usePageTitle } from "@/shared/ui/hooks/use-page-title";

export function AgentManagementPage() {
  usePageTitle("에이전트 관리");

  const { isPanelOpen, setPanelOpen } = useAgentEditorStore();

  const agentsQuery = useQuery({
    queryKey: queryKeys.agents.list(),
    queryFn: listAgents,
  });

  return (
    <PageShell
      title="에이전트 관리"
      description="신규 에이전트를 생성하고 현재 등록된 에이전트 목록을 확인합니다."
      actions={
        <button className="button" onClick={() => setPanelOpen(!isPanelOpen)}>
          {isPanelOpen ? "생성 패널 닫기" : "새 에이전트"}
        </button>
      }
    >
      {isPanelOpen ? (
        <section className="section-card">
          <AgentCreateForm onSuccess={() => undefined} />
        </section>
      ) : null}

      <section className="section-card">
        {agentsQuery.isPending ? <p>목록 로딩 중...</p> : null}
        {agentsQuery.isError ? <p>에이전트 목록을 불러오지 못했습니다.</p> : null}
        {agentsQuery.data ? (
          <ul className="agent-list">
            {agentsQuery.data.map((agent) => (
              <li key={agent.id} className="agent-card">
                <div className="row">
                  <strong>{agent.displayName}</strong>
                  <span className="badge">{agent.type}</span>
                </div>
                <p>{agent.personaSummary}</p>
                <p>
                  역할: <strong>{agent.roleName}</strong>
                </p>
                <p>
                  목표: <strong>{agent.primaryGoal}</strong>
                </p>
              </li>
            ))}
          </ul>
        ) : null}
      </section>
    </PageShell>
  );
}
