import { useEffect } from "react";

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
    if (!normalizedWorkdir) {
      setDirectiveMessage("");
      return;
    }

    if (operatingMode) {
      setDirectiveOperatingMode(operatingMode);
    }
  }, [normalizedWorkdir, operatingMode, setDirectiveMessage, setDirectiveOperatingMode]);

  useEffect(() => {
    agents?.forEach((agent) => {
      registerAgentAliases(agent.id, [
        agent.id,
        agent.roleName,
        agent.displayName,
        agent.type,
      ]);
    });
  }, [agents, registerAgentAliases]);
}
