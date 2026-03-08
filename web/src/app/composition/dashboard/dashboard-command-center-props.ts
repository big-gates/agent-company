import type { DashboardCommandCenterPropsModel } from "@/app/composition/dashboard/dashboard-command-center-panel-types";
import type { DashboardCommandCenterPanelProps } from "@/app/composition/dashboard/dashboard-command-center-panel-types";
import {
  buildDashboardAdvancedControlsProps,
  buildDashboardCycleOverviewProps,
  buildDashboardHeroProps,
  buildDashboardInsightsProps,
  buildDashboardTaskSectionProps,
} from "@/app/composition/dashboard/dashboard-command-center-section-builders";

export type { DashboardCommandCenterPanelProps } from "@/app/composition/dashboard/dashboard-command-center-panel-types";

export function getDashboardCommandCenterProps(
  props: DashboardCommandCenterPanelProps,
): DashboardCommandCenterPropsModel {
  return {
    groupOptions: props.groupOptions,
    selectedGroupId: props.selectedGroupId,
    onSelectedGroupChange: props.setSelectedChiefGroupId,
    heroProps: buildDashboardHeroProps(props),
    insightsProps: buildDashboardInsightsProps(props),
    cycleOverviewProps: buildDashboardCycleOverviewProps(props),
    approvalInboxItems: props.stageCoordination.approvalInboxItems,
    taskSectionProps: buildDashboardTaskSectionProps(props),
    advancedControlsProps: buildDashboardAdvancedControlsProps(props),
  };
}
