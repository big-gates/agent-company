import type { RuntimeEvent } from "@/features/runtime-control/model/runtime-types";

export type AgentExecutionStatus = "busy" | "active" | "idle";

export type AgentExecutionSnapshot = {
  agentId: string;
  status: AgentExecutionStatus;
  statusLabel: string;
  statusColor: string;
  headline: string;
  detail: string;
  updatedAgo: string;
  workRef: string;
  history: RuntimeEvent[];
};

export type AgentExecutionSummary = Omit<AgentExecutionSnapshot, "agentId" | "history">;
