import type { RuntimeMetricsResponse } from "@/features/runtime-control/model/runtime-types";

interface DashboardInsightsKpiRowProps {
  completedTaskCount: number;
  contextWarnings: RuntimeMetricsResponse["contextWarnings"];
  inboxCount: number;
  inProgressTaskCount: number;
}

export function DashboardInsightsKpiRow({
  completedTaskCount,
  contextWarnings,
  inboxCount,
  inProgressTaskCount,
}: DashboardInsightsKpiRowProps) {
  return (
    <div className="ceo-kpi-row">
      <div className="ceo-kpi-item">
        <span>진행 중</span>
        <strong style={{ color: inProgressTaskCount > 0 ? "#38bdf8" : "#94a3b8" }}>
          {inProgressTaskCount}
        </strong>
      </div>
      <div className="ceo-kpi-divider" />
      <div className="ceo-kpi-item">
        <span>승인 대기</span>
        <strong style={{ color: inboxCount > 0 ? "#fb923c" : "#94a3b8" }}>
          {inboxCount}
        </strong>
      </div>
      <div className="ceo-kpi-divider" />
      <div className="ceo-kpi-item">
        <span>완료</span>
        <strong style={{ color: completedTaskCount > 0 ? "#4ade80" : "#94a3b8" }}>
          {completedTaskCount}
        </strong>
      </div>
      <div className="ceo-kpi-divider" />
      <div className="ceo-kpi-item">
        <span>컨텍스트 경고</span>
        <strong style={{ color: contextWarnings.length > 0 ? "#f59e0b" : "#94a3b8" }}>
          {contextWarnings.length}
        </strong>
      </div>
    </div>
  );
}
