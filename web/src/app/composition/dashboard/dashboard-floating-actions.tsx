import type { ReactNode } from "react";

interface DashboardFloatingActionsProps {
  completedTaskCount: number;
  hasUnreadReports: boolean;
  unreadReportCount: number;
  onOpenReports: () => void;
  onToggleOrganization: () => void;
  onToggleAddPanel: () => void;
  addAgentPopover: ReactNode;
  organizationPopover: ReactNode;
}

export function DashboardFloatingActions({
  completedTaskCount,
  hasUnreadReports,
  unreadReportCount,
  onOpenReports,
  onToggleOrganization,
  onToggleAddPanel,
  addAgentPopover,
  organizationPopover,
}: DashboardFloatingActionsProps) {
  return (
    <div
      style={{
        position: "fixed",
        top: "20px",
        right: "20px",
        zIndex: 360,
        display: "flex",
        gap: "12px",
        alignItems: "flex-start",
        flexWrap: "wrap",
        justifyContent: "flex-end",
      }}
    >
      <button
        type="button"
        className={`button dashboard-report-launcher${hasUnreadReports ? " dashboard-report-launcher-alert" : ""}`}
        style={{ fontWeight: "700", padding: "12px 16px" }}
        onClick={onOpenReports}
      >
        <span className="dashboard-report-launcher-icon">📋</span>
        <span className="dashboard-report-launcher-label">보고서</span>
        <span className="dashboard-report-launcher-total">{completedTaskCount}</span>
        {hasUnreadReports && (
          <span className="dashboard-report-launcher-unread">NEW {unreadReportCount}</span>
        )}
      </button>

      <button
        className="button"
        style={{ fontWeight: "700", padding: "12px 20px" }}
        onClick={onToggleOrganization}
      >
        📊 조직도
      </button>

      <button
        className="button"
        style={{ fontWeight: "700", padding: "12px 20px" }}
        onClick={onToggleAddPanel}
      >
        ＋ 추가
      </button>

      {addAgentPopover}
      {organizationPopover}
    </div>
  );
}
