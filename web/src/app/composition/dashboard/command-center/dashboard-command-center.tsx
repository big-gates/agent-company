import type { ComponentProps } from "react";

import { DashboardAdvancedControls } from "@/app/composition/dashboard/advanced-controls/dashboard-advanced-controls";
import { DashboardApprovalInbox } from "@/app/composition/dashboard/approval/dashboard-approval-inbox";
import { DashboardCycleOverview } from "@/app/composition/dashboard/stage/dashboard-cycle-overview";
import { DashboardDirectiveHero } from "@/app/composition/dashboard/directive/dashboard-directive-hero";
import { DashboardInsightsPanel } from "@/app/composition/dashboard/insights/dashboard-insights-panel";
import { DashboardTaskSection } from "@/app/composition/dashboard/tasks/dashboard-task-section";

type GroupOption = {
  groupId: string;
  groupName: string;
};

interface DashboardCommandCenterProps {
  advancedControlsProps: ComponentProps<typeof DashboardAdvancedControls>;
  approvalInboxItems: ComponentProps<typeof DashboardApprovalInbox>["items"];
  cycleOverviewProps: ComponentProps<typeof DashboardCycleOverview>;
  groupOptions: GroupOption[];
  heroProps: ComponentProps<typeof DashboardDirectiveHero>;
  insightsProps: ComponentProps<typeof DashboardInsightsPanel>;
  selectedGroupId: string;
  taskSectionProps: ComponentProps<typeof DashboardTaskSection>;
  onSelectedGroupChange: (value: string) => void;
}

export function DashboardCommandCenter({
  advancedControlsProps,
  approvalInboxItems,
  cycleOverviewProps,
  groupOptions,
  heroProps,
  insightsProps,
  selectedGroupId,
  taskSectionProps,
  onSelectedGroupChange,
}: DashboardCommandCenterProps) {
  return (
    <section className="team-capacity-panel ceo-command-center">
      <header className="ceo-cc-header">
        <div>
          <p className="ceo-cc-eyebrow">CEO Command Center</p>
          <h3 className="ceo-cc-title">지휘 본부</h3>
        </div>
        {groupOptions.length > 1 && (
          <label
            style={{
              display: "flex",
              flexDirection: "column",
              gap: "4px",
              alignItems: "flex-end",
            }}
          >
            <span
              style={{
                fontSize: "11px",
                fontWeight: 600,
                color: "rgba(148, 163, 184, 0.92)",
              }}
            >
              대상 Orchestrator
            </span>
            <select
              className="ceo-cc-group-select"
              value={selectedGroupId}
              onChange={(event) => onSelectedGroupChange(event.target.value)}
              title="Directive와 스케일링 대상 orchestrator를 선택합니다."
            >
              {groupOptions.map((group) => (
                <option key={group.groupId} value={group.groupId}>
                  {group.groupName}
                </option>
              ))}
            </select>
          </label>
        )}
      </header>

      <DashboardDirectiveHero {...heroProps} />
      <DashboardInsightsPanel {...insightsProps} />
      <DashboardCycleOverview {...cycleOverviewProps} />
      <DashboardApprovalInbox items={approvalInboxItems} />
      <DashboardTaskSection {...taskSectionProps} />
      <DashboardAdvancedControls {...advancedControlsProps} />
    </section>
  );
}
