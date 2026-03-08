import type { AgentType } from "@/features/agent-management/model/types";
import type {
  AgentCommandResponse,
  AgentGuidelinesResponse,
  AgentProvidersResponse,
} from "@/features/agent-management/model/agent-runtime";
import {
  requestRuntimeJson,
  requireWorkdir,
} from "@/shared/api/runtime-client";

export async function getAgentProviders() {
  return await requestRuntimeJson<AgentProvidersResponse>("/api/runtime/providers");
}

export async function getAgentGuidelines(workdir: string) {
  const normalized = requireWorkdir(workdir);
  const encoded = encodeURIComponent(normalized);
  return await requestRuntimeJson<AgentGuidelinesResponse>(
    `/api/runtime/agent-guidelines?workdir=${encoded}`,
  );
}

export async function sendAgentCommand(
  workdir: string,
  agentId: string,
  agentType: AgentType,
  command: string,
) {
  const normalized = requireWorkdir(workdir);
  return await requestRuntimeJson<AgentCommandResponse>("/api/runtime/command", {
    method: "POST",
    body: JSON.stringify({
      workdir: normalized,
      agentId,
      agentType,
      command,
    }),
  });
}

export async function cancelAgentCommand(
  workdir: string,
  agentId: string,
  requestId: string,
) {
  const normalized = requireWorkdir(workdir);
  return await requestRuntimeJson<AgentCommandResponse>(
    "/api/runtime/command/cancel",
    {
      method: "POST",
      body: JSON.stringify({
        workdir: normalized,
        agentId,
        requestId,
      }),
    },
  );
}
