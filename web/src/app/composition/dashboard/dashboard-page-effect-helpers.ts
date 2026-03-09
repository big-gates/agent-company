import type { Agent } from "@/features/agent-management/model/types";
import type { RuntimeOperatingMode } from "@/features/runtime-control/model/runtime-types";

export function syncDashboardDirectiveOperatingMode({
  normalizedWorkdir,
  operatingMode,
  setDirectiveMessage,
  setDirectiveOperatingMode,
}: {
  normalizedWorkdir: string;
  operatingMode: RuntimeOperatingMode | undefined;
  setDirectiveMessage: (message: string) => void;
  setDirectiveOperatingMode: (mode: RuntimeOperatingMode) => void;
}) {
  if (!normalizedWorkdir) {
    setDirectiveMessage("");
    return;
  }

  if (operatingMode) {
    setDirectiveOperatingMode(operatingMode);
  }
}

export function registerDashboardAgentAliases({
  agents,
  registerAgentAliases,
}: {
  agents: Agent[] | undefined;
  registerAgentAliases: (agentId: string, aliases: string[]) => void;
}) {
  agents?.forEach((agent) => {
    registerAgentAliases(agent.id, [
      agent.id,
      agent.roleName,
      agent.displayName,
      agent.type,
    ]);
  });
}
