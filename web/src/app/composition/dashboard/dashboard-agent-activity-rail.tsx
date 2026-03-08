import type { Agent } from "@/features/agent-management/model/types";
import type { RuntimeEvent } from "@/features/runtime-control/model/runtime-types";

interface AgentExecutionStatusCounts {
  total: number;
  busy: number;
  active: number;
  idle: number;
}

interface AgentExecutionSnapshot {
  agentId: string;
  statusLabel: string;
  statusColor: string;
  headline: string;
  detail: string;
  updatedAgo: string;
  history: RuntimeEvent[];
}

interface DashboardAgentActivityRailProps {
  agents: Agent[];
  executionStatusCounts: AgentExecutionStatusCounts;
  snapshots: AgentExecutionSnapshot[];
  formatOrgLevelLabel: (level: string) => string;
  formatHistoryLabel: (event: RuntimeEvent) => string;
  formatMemo: (event: RuntimeEvent) => string;
  truncateMessage: (value: string, max?: number) => string;
}

export function DashboardAgentActivityRail({
  agents,
  executionStatusCounts,
  snapshots,
  formatOrgLevelLabel,
  formatHistoryLabel,
  formatMemo,
  truncateMessage,
}: DashboardAgentActivityRailProps) {
  return (
    <section className="agent-activity-rail">
      <header className="agent-activity-rail-header">
        <div>
          <p>실시간 팀 브리핑</p>
          <h3>누가 지금 무엇을 하는지</h3>
        </div>
        <span>총 {executionStatusCounts.total}명</span>
      </header>
      <div className="agent-activity-rail-stats">
        <div>
          <span>진행 중</span>
          <strong>{executionStatusCounts.busy}</strong>
        </div>
        <div>
          <span>업데이트 중</span>
          <strong>{executionStatusCounts.active}</strong>
        </div>
        <div>
          <span>대기 중</span>
          <strong>{executionStatusCounts.idle}</strong>
        </div>
      </div>

      <div className="agent-activity-rail-list">
        {snapshots.length === 0 ? (
          <p className="agent-activity-empty">에이전트가 시작되면 진행 상황이 여기에 표시됩니다.</p>
        ) : (
          snapshots.map((snapshot) => {
            const agent = agents.find((item) => item.id === snapshot.agentId);
            if (!agent) {
              return null;
            }

            return (
              <article key={`activity-${agent.id}`} className="agent-activity-card">
                <div className="agent-activity-card-head">
                  <div>
                    <strong>{agent.displayName}</strong>
                    <span>
                      {formatOrgLevelLabel(agent.orgLevel)} · {agent.roleName}
                    </span>
                  </div>
                  <span
                    className="agent-activity-status"
                    style={{
                      borderColor: `${snapshot.statusColor}55`,
                      color: snapshot.statusColor,
                      background: `${snapshot.statusColor}1a`,
                    }}
                  >
                    {snapshot.statusLabel}
                  </span>
                </div>
                <p className="agent-activity-headline">{snapshot.headline}</p>
                <p className="agent-activity-detail">{snapshot.detail}</p>
                <p className="agent-activity-meta">최근 업데이트: {snapshot.updatedAgo}</p>
                {snapshot.history.length > 0 ? (
                  <ul className="agent-activity-history">
                    {snapshot.history.slice(0, 3).map((event, index) => (
                      <li key={`${agent.id}-${event.timestamp}-${index}`}>
                        <span>{formatHistoryLabel(event)}</span>
                        <p>{truncateMessage(formatMemo(event), 68)}</p>
                      </li>
                    ))}
                  </ul>
                ) : null}
              </article>
            );
          })
        )}
      </div>
    </section>
  );
}
