import { useEffect, useRef } from "react";
import type { WsEvent } from "@/shared/types/project-types";

interface UseProjectWebSocketOptions {
  onEvent?: (event: WsEvent) => void;
}

export function useProjectWebSocket(
  projectId: string | undefined,
  options?: UseProjectWebSocketOptions,
) {
  const wsRef = useRef<WebSocket | null>(null);
  const reconnectTimer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const optionsRef = useRef(options);
  optionsRef.current = options;

  useEffect(() => {
    if (!projectId) return;

    let disposed = false;

    function connect() {
      if (disposed) return;

      const protocol = window.location.protocol === "https:" ? "wss:" : "ws:";
      const host = "127.0.0.1:4070";
      const url = `${protocol}//${host}/ws/projects/${encodeURIComponent(projectId!)}`;

      const ws = new WebSocket(url);
      wsRef.current = ws;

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
          reconnectTimer.current = setTimeout(connect, 3000);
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
    };
  }, [projectId]);
}
