import { useEffect } from "react";

import {
  registerDashboardAgentAliases,
  syncDashboardDirectiveOperatingMode,
} from "@/app/composition/dashboard/page/dashboard-page-effect-helpers";
import type { Agent } from "@/features/agent-management/model/types";
import type { RuntimeOperatingMode } from "@/features/runtime-control/model/runtime-types";
import { usePageTitle } from "@/shared/ui/hooks/use-page-title";

type UseDashboardPageEffectsParams = {
  agents: Agent[] | undefined;
  normalizedWorkdir: string;
  operatingMode: RuntimeOperatingMode | undefined;
  registerAgentAliases: (agentId: string, aliases: string[]) => void;
  setDirectiveMessage: (message: string) => void;
  setDirectiveOperatingMode: (mode: RuntimeOperatingMode) => void;
};

export function useDashboardPageEffects({
  agents,
  normalizedWorkdir,
  operatingMode,
  registerAgentAliases,
  setDirectiveMessage,
  setDirectiveOperatingMode,
}: UseDashboardPageEffectsParams) {
  usePageTitle("Spatial Agent Canvas");

  useEffect(() => {
    syncDashboardDirectiveOperatingMode({
      normalizedWorkdir,
      operatingMode,
      setDirectiveMessage,
      setDirectiveOperatingMode,
    });
  }, [normalizedWorkdir, operatingMode, setDirectiveMessage, setDirectiveOperatingMode]);

  useEffect(() => {
    registerDashboardAgentAliases({
      agents,
      registerAgentAliases,
    });
  }, [agents, registerAgentAliases]);
}
