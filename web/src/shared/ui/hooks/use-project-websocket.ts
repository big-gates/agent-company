import { useEffect, useRef, useState } from "react";
import type { WsEvent } from "@/shared/types/project-types";

type ConnectionStatus = "connecting" | "connected" | "disconnected";

interface UseProjectWebSocketOptions {
  onEvent?: (event: WsEvent) => void;
}

export function useProjectWebSocket(
  projectId: string | undefined,
  options?: UseProjectWebSocketOptions,
): { connectionStatus: ConnectionStatus } {
  const wsRef = useRef<WebSocket | null>(null);
  const reconnectTimer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const attemptRef = useRef(0);
  const optionsRef = useRef(options);
  optionsRef.current = options;

  const [connectionStatus, setConnectionStatus] =
    useState<ConnectionStatus>("disconnected");

  useEffect(() => {
    if (!projectId) {
      setConnectionStatus("disconnected");
      return;
    }

    let disposed = false;

    function connect() {
      if (disposed) return;

      setConnectionStatus("connecting");

      const protocol = window.location.protocol === "https:" ? "wss:" : "ws:";
      const host = "127.0.0.1:4070";
      const url = `${protocol}//${host}/ws/projects/${encodeURIComponent(projectId!)}`;

      const ws = new WebSocket(url);
      wsRef.current = ws;

      ws.onopen = () => {
        attemptRef.current = 0;
        setConnectionStatus("connected");
      };

      ws.onmessage = (event) => {
        try {
          const data = JSON.parse(event.data as string) as WsEvent;
          optionsRef.current?.onEvent?.(data);
        } catch {
          // ignore non-JSON messages
        }
      };

      ws.onclose = () => {
        if (!disposed) {
          setConnectionStatus("disconnected");
          const delay = Math.min(
            1000 * Math.pow(2, attemptRef.current),
            30000,
          ) + Math.random() * 1000;
          attemptRef.current += 1;
          reconnectTimer.current = setTimeout(connect, delay);
        }
      };

      ws.onerror = () => {
        ws.close();
      };
    }

    connect();

    return () => {
      disposed = true;
      clearTimeout(reconnectTimer.current);
      wsRef.current?.close();
      wsRef.current = null;
      setConnectionStatus("disconnected");
    };
  }, [projectId]);

  return { connectionStatus };
}
