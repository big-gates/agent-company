import type { DashboardCommandCenterPropsModel } from "@/app/composition/dashboard/command-center/dashboard-command-center-model";
import type { DashboardCommandCenterPanelProps } from "@/app/composition/dashboard/command-center/dashboard-command-center-model";
import {
  buildDashboardAdvancedControlsProps,
  buildDashboardCycleOverviewProps,
  buildDashboardHeroProps,
  buildDashboardInsightsProps,
  buildDashboardTaskSectionProps,
} from "@/app/composition/dashboard/command-center/dashboard-command-center-section-builders";

export type { DashboardCommandCenterPanelProps } from "@/app/composition/dashboard/command-center/dashboard-command-center-model";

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
