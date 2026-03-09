import type {
  RuntimeEvent,
  RuntimeSocketMessage,
} from "@/features/runtime-control/model/runtime-types";

export function isRuntimeSocketMessage(value: unknown): value is RuntimeSocketMessage {
  if (!value || typeof value !== "object") {
    return false;
  }

  return "type" in value && typeof value.type === "string";
}

export function toAgentActivityEvent(
  message: Extract<RuntimeSocketMessage, { type: "runtime:agent_stream" }>,
): RuntimeEvent {
  const stream = message.payload.stream;

  return {
    timestamp: message.payload.timestamp,
    level: stream === "stderr" ? "warning" : "info",
    stage: stream.toUpperCase(),
    agent: message.payload.agent,
    workdir: message.payload.workdir,
    workId: message.payload.requestId,
    operatingMode: "adaptive",
    riskLevel: stream === "stderr" ? "high" : "unknown",
    policyHash: "unknown",
    message: message.payload.content,
    source: "runtime:agent_stream",
  };
}
