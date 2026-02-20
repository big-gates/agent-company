import { useEffect, useMemo, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import { useTerminalStore } from "@/features/agent-management/store/terminal-store";
import {
  getRuntimeStatus,
  getRuntimeWebSocketUrl,
  initRuntime,
  startRuntime,
  stopRuntime,
} from "@/features/runtime-control/api/runtime-api";
import type {
  RuntimeSnapshot,
  RuntimeSocketMessage,
} from "@/features/runtime-control/model/runtime-types";
import { useRuntimeControlStore } from "@/features/runtime-control/store/runtime-control-store";
import { queryKeys } from "@/shared/api/query-keys";

type RuntimeControlPanelProps = {
  className?: string;
};

type SocketStatus = "connecting" | "connected" | "disconnected";

function getErrorMessage(error: unknown) {
  if (error instanceof Error) {
    return error.message;
  }

  return "";
}

function formatRuntimeStatus(value: unknown) {
  if (typeof value !== "string") {
    return "unknown";
  }

  return value;
}

function isRuntimeSocketMessage(value: unknown): value is RuntimeSocketMessage {
  if (!value || typeof value !== "object") {
    return false;
  }

  return "type" in value && typeof value.type === "string";
}

function patchSnapshotWithLog(
  previous: RuntimeSnapshot,
  payload: { stream: "stdout" | "stderr"; line: string },
): RuntimeSnapshot {
  const key = payload.stream;
  const lines = [...previous[key]];
  lines.unshift(payload.line);
  lines.splice(80);

  return {
    ...previous,
    [key]: lines,
  };
}

function getSocketBadgeClass(status: SocketStatus) {
  if (status === "connected") {
    return "badge runtime-status-badge connected";
  }

  if (status === "connecting") {
    return "badge runtime-status-badge connecting";
  }

  return "badge runtime-status-badge disconnected";
}

export function RuntimeControlPanel({ className }: RuntimeControlPanelProps) {
  const queryClient = useQueryClient();
  const { workdir, setWorkdir } = useRuntimeControlStore();
  const appendLog = useTerminalStore((state) => state.appendLog);

  const [socketStatus, setSocketStatus] = useState<SocketStatus>("disconnected");
  const [socketError, setSocketError] = useState("");

  const normalizedWorkdir = workdir.trim();
  const hasWorkdir = normalizedWorkdir.length > 0;
  const runtimeQueryKey = queryKeys.runtime.status(
    hasWorkdir ? normalizedWorkdir : "empty",
  );

  const runtimeStatusQuery = useQuery({
    queryKey: runtimeQueryKey,
    queryFn: () => getRuntimeStatus(normalizedWorkdir),
    enabled: hasWorkdir,
    refetchInterval: false,
  });

  useEffect(() => {
    if (!hasWorkdir) {
      setSocketStatus("disconnected");
      setSocketError("");
      return;
    }

    const wsUrl = getRuntimeWebSocketUrl();
    const socket = new WebSocket(wsUrl);

    setSocketStatus("connecting");
    setSocketError("");

    socket.onopen = () => {
      setSocketStatus("connected");
      socket.send(
        JSON.stringify({
          type: "runtime:subscribe",
          workdir: normalizedWorkdir,
        }),
      );
    };

    socket.onmessage = (event) => {
      try {
        const parsed = JSON.parse(String(event.data)) as unknown;
        if (!isRuntimeSocketMessage(parsed)) {
          return;
        }

        if (parsed.type === "runtime:agent_stream") {
          const line = `[${parsed.payload.stream}] ${parsed.payload.content}`;
          appendLog(parsed.payload.agent, line);
          return;
        }

        if (parsed.type === "runtime:snapshot") {
          const snapshot = parsed.payload;
          if (!snapshot.workdir) {
            return;
          }

          queryClient.setQueryData(queryKeys.runtime.status(snapshot.workdir), snapshot);
          return;
        }

        if (parsed.type === "runtime:log") {
          if (parsed.payload.workdir !== normalizedWorkdir) {
            return;
          }

          queryClient.setQueryData<RuntimeSnapshot | undefined>(
            queryKeys.runtime.status(normalizedWorkdir),
            (previous) => {
              if (!previous) {
                return previous;
              }

              return patchSnapshotWithLog(previous, {
                stream: parsed.payload.stream,
                line: parsed.payload.line,
              });
            },
          );

          return;
        }

        if (parsed.type === "runtime:error") {
          setSocketError(parsed.payload.message);
        }
      } catch {
        // no-op
      }
    };

    socket.onerror = () => {
      setSocketStatus("disconnected");
      setSocketError("WebSocket 연결 오류가 발생했습니다.");
    };

    socket.onclose = () => {
      setSocketStatus("disconnected");
    };

    return () => {
      socket.close();
    };
  }, [appendLog, hasWorkdir, normalizedWorkdir, queryClient]);

  const refreshStatus = async () => {
    if (!hasWorkdir) {
      return;
    }

    await queryClient.invalidateQueries({ queryKey: runtimeQueryKey });
  };

  const initMutation = useMutation({
    mutationFn: initRuntime,
    onSuccess: refreshStatus,
  });

  const startMutation = useMutation({
    mutationFn: startRuntime,
    onSuccess: refreshStatus,
  });

  const stopMutation = useMutation({
    mutationFn: stopRuntime,
    onSuccess: refreshStatus,
  });

  const isMutating =
    initMutation.isPending || startMutation.isPending || stopMutation.isPending;

  const events = useMemo(() => {
    if (!runtimeStatusQuery.data?.events) {
      return [];
    }

    return [...runtimeStatusQuery.data.events].reverse();
  }, [runtimeStatusQuery.data?.events]);

  const combinedError =
    socketError ||
    getErrorMessage(runtimeStatusQuery.error) ||
    getErrorMessage(initMutation.error) ||
    getErrorMessage(startMutation.error) ||
    getErrorMessage(stopMutation.error) ||
    "";

  const runtimeStateStatus = formatRuntimeStatus(
    runtimeStatusQuery.data?.runtimeState?.status,
  );

  return (
    <section className={className ? `section-card ${className}` : "section-card"}>
      <div className="runtime-header">
        <h3>Runtime Control</h3>
        <div className="runtime-header-badges">
          <span className={getSocketBadgeClass(socketStatus)}>ws: {socketStatus}</span>
          <span className="badge runtime-status-badge">
            {runtimeStatusQuery.data?.isRunning ? "running" : "stopped"}
          </span>
        </div>
      </div>

      <div className="form-grid">
        <div className="form-field">
          <label htmlFor="runtime-workdir">Working Directory</label>
          <input
            id="runtime-workdir"
            placeholder="/Users/you/project 또는 /tmp/demo"
            value={workdir}
            onChange={(event) => setWorkdir(event.target.value)}
          />
        </div>
      </div>

      <div className="runtime-button-row">
        <button
          className="button"
          disabled={!hasWorkdir || isMutating}
          onClick={() => initMutation.mutate(normalizedWorkdir)}
        >
          .agentCompany 초기화
        </button>

        <button
          className="button"
          disabled={!hasWorkdir || isMutating}
          onClick={() => startMutation.mutate(normalizedWorkdir)}
        >
          런타임 시작
        </button>

        <button
          className="button secondary"
          disabled={!hasWorkdir || isMutating}
          onClick={() => stopMutation.mutate(normalizedWorkdir)}
        >
          런타임 중지
        </button>

        <button
          className="button secondary"
          disabled={!hasWorkdir || runtimeStatusQuery.isFetching}
          onClick={() => {
            void refreshStatus();
          }}
        >
          상태 새로고침
        </button>
      </div>

      <div className="runtime-summary-grid">
        <article className="runtime-summary-item">
          <h4>workdir</h4>
          <p>{runtimeStatusQuery.data?.workdir ?? "-"}</p>
        </article>
        <article className="runtime-summary-item">
          <h4>initialized</h4>
          <p>{String(runtimeStatusQuery.data?.initialized ?? false)}</p>
        </article>
        <article className="runtime-summary-item">
          <h4>runtime status</h4>
          <p>{runtimeStateStatus}</p>
        </article>
        <article className="runtime-summary-item">
          <h4>events</h4>
          <p>{runtimeStatusQuery.data?.events.length ?? 0}</p>
        </article>
      </div>

      {combinedError ? <p className="runtime-error">{combinedError}</p> : null}

      <div className="runtime-events-wrapper">
        <h4>실시간 이벤트</h4>
        {events.length === 0 ? <p>표시할 이벤트가 없습니다.</p> : null}
        {events.length > 0 ? (
          <ul className="runtime-events">
            {events.map((event, index) => (
              <li key={`${event.timestamp}-${index}`} className="runtime-event-item">
                <div className="runtime-event-meta">
                  <strong>{event.stage}</strong>
                  <span>{event.agent}</span>
                  <span>{event.workId}</span>
                  <span>{event.source ?? "template"}</span>
                  <span>{new Date(event.timestamp).toLocaleTimeString()}</span>
                </div>
                <p>{event.message}</p>
              </li>
            ))}
          </ul>
        ) : null}
      </div>
    </section>
  );
}
