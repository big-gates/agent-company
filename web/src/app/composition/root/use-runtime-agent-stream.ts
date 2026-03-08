import { useEffect } from "react";

import { getRuntimeWebSocketUrl } from "@/shared/api/runtime-client";
import { useTerminalStore } from "@/shared/state/runtime-shell-store";

type RuntimeAgentStreamMessage = {
  type: "runtime:agent_stream";
  payload: {
    workdir: string;
    agent: string;
    stream: "stdout" | "stderr" | "system";
    content: string;
  };
};

function isRuntimeAgentStreamMessage(
  value: unknown,
): value is RuntimeAgentStreamMessage {
  if (!value || typeof value !== "object") {
    return false;
  }

  if (!("type" in value) || value.type !== "runtime:agent_stream") {
    return false;
  }

  if (!("payload" in value) || !value.payload || typeof value.payload !== "object") {
    return false;
  }

  const payload = value.payload;
  return (
    "workdir" in payload &&
    typeof payload.workdir === "string" &&
    "agent" in payload &&
    typeof payload.agent === "string" &&
    "stream" in payload &&
    typeof payload.stream === "string" &&
    "content" in payload &&
    typeof payload.content === "string"
  );
}

export function useRuntimeAgentStream(workdir: string) {
  const appendLog = useTerminalStore((state) => state.appendLog);

  useEffect(() => {
    const normalizedWorkdir = workdir.trim();
    if (!normalizedWorkdir) {
      return;
    }

    let isStaleConnection = false;
    const socket = new WebSocket(getRuntimeWebSocketUrl());

    socket.onopen = () => {
      if (isStaleConnection) {
        return;
      }

      socket.send(
        JSON.stringify({
          type: "runtime:subscribe",
          workdir: normalizedWorkdir,
        }),
      );
    };

    socket.onmessage = (event) => {
      if (isStaleConnection) {
        return;
      }

      try {
        const parsed = JSON.parse(String(event.data)) as unknown;
        if (!isRuntimeAgentStreamMessage(parsed)) {
          return;
        }

        // Server-side websocket subscription already filters by workdir.
        appendLog(parsed.payload.agent, parsed.payload.content);
      } catch {
        // no-op
      }
    };

    return () => {
      isStaleConnection = true;
      socket.close();
    };
  }, [appendLog, workdir]);
}
