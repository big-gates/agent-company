import { DashboardCommandCenter } from "@/app/composition/dashboard/dashboard-command-center";
import {
  getDashboardCommandCenterProps,
  type DashboardCommandCenterPanelProps,
} from "@/app/composition/dashboard/dashboard-command-center-props";

export function DashboardCommandCenterPanel(
  props: DashboardCommandCenterPanelProps,
) {
  return <DashboardCommandCenter {...getDashboardCommandCenterProps(props)} />;
}
