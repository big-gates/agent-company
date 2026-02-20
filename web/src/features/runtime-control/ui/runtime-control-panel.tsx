import { useEffect, useState } from "react";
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
import { cn } from "@/shared/utils/cn";

type RuntimeControlPanelProps = {
  className?: string;
  workdir?: string;
  onClose?: () => void;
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

export function RuntimeControlPanel({
  className,
  workdir,
  onClose,
}: RuntimeControlPanelProps) {
  const queryClient = useQueryClient();
  const { workdir: selectedWorkdir } = useRuntimeControlStore();
  const { appendLog } = useTerminalStore();

  const activeWorkdir = (workdir ?? selectedWorkdir).trim();
  const hasWorkdir = activeWorkdir.length > 0;
  const runtimeQueryKey = queryKeys.runtime.status(
    hasWorkdir ? activeWorkdir : "empty",
  );

  const [socketStatus, setSocketStatus] = useState<SocketStatus>("disconnected");
  const [socketError, setSocketError] = useState("");

  const runtimeStatusQuery = useQuery({
    queryKey: runtimeQueryKey,
    queryFn: () => getRuntimeStatus(activeWorkdir),
    enabled: hasWorkdir,
    refetchInterval: false,
  });

  useEffect(() => {
    if (!hasWorkdir) {
      setSocketStatus("disconnected");
      setSocketError("");
      return;
    }

    let isStaleConnection = false;
    const wsUrl = getRuntimeWebSocketUrl();
    const socket = new WebSocket(wsUrl);

    setSocketStatus("connecting");
    setSocketError("");

    socket.onopen = () => {
      if (isStaleConnection) {
        return;
      }

      setSocketStatus("connected");
      socket.send(
        JSON.stringify({
          type: "runtime:subscribe",
          workdir: activeWorkdir,
        }),
      );
    };

    socket.onmessage = (event) => {
      if (isStaleConnection) {
        return;
      }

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
          if (parsed.payload.workdir !== activeWorkdir) {
            return;
          }

          queryClient.setQueryData<RuntimeSnapshot | undefined>(
            queryKeys.runtime.status(activeWorkdir),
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
      if (isStaleConnection) {
        return;
      }

      setSocketStatus("disconnected");
      setSocketError("WebSocket 연결 오류가 발생했습니다.");
    };

    socket.onclose = () => {
      if (isStaleConnection) {
        return;
      }

      setSocketStatus("disconnected");
    };

    return () => {
      isStaleConnection = true;
      socket.close();
    };
  }, [activeWorkdir, appendLog, hasWorkdir, queryClient]);

  const refreshStatus = async () => {
    if (!hasWorkdir) {
      return;
    }

    await queryClient.invalidateQueries({ queryKey: runtimeQueryKey });
  };

  const initMutation = useMutation({
    mutationFn: (input: { workdir: string; reset?: boolean }) =>
      initRuntime(input.workdir, { reset: input.reset }),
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
  const isInitialized = runtimeStatusQuery.data?.initialized ?? false;
  const isSocketConnected = socketStatus === "connected";
  const isRuntimeRunning =
    runtimeStatusQuery.data?.isRunning ?? runtimeStateStatus === "running";
  const canStart = hasWorkdir && isSocketConnected && !isMutating && !isRuntimeRunning;
  const canStop = hasWorkdir && isSocketConnected && !isMutating && isRuntimeRunning;

  const handleInitialize = () => {
    if (!hasWorkdir) {
      return;
    }

    if (!isInitialized) {
      initMutation.mutate({ workdir: activeWorkdir, reset: false });
      return;
    }

    const confirmed = window.confirm(
      "이미 초기화된 프로젝트입니다.\n기존 .agentCompany 데이터를 모두 삭제하고 다시 초기화할까요?",
    );
    if (!confirmed) {
      return;
    }

    initMutation.mutate({ workdir: activeWorkdir, reset: true });
  };

  return (
    <section className={cn("section-card runtime-control-panel", className)}>
      <div className="runtime-header">
        <div className="runtime-header-main">
          <div className="runtime-header-info">
            <h3>Runtime Control</h3>
            <p title={activeWorkdir}>
              {hasWorkdir
                ? activeWorkdir
                : "좌측 상단 메뉴에서 워킹 디렉토리를 추가해 주세요."}
            </p>
          </div>

          {onClose ? (
            <button
              type="button"
              className="runtime-header-close"
              onClick={onClose}
              aria-label="Runtime Control 닫기"
            >
              ×
            </button>
          ) : null}
        </div>

        <div className="runtime-header-badges">
          <span className={getSocketBadgeClass(socketStatus)}>ws: {socketStatus}</span>
          <span className="badge runtime-status-badge">
            {runtimeStatusQuery.data?.isRunning ? "running" : "stopped"}
          </span>
        </div>
      </div>

      <div className="runtime-panel-body">
        <div className="runtime-button-row">
          <button
            className="button"
            disabled={!hasWorkdir || isMutating}
            onClick={handleInitialize}
          >
            초기화
          </button>

          <button
            className={cn(
              "button runtime-action-button",
              canStart
                ? "runtime-action-start-active"
                : "runtime-action-inactive",
            )}
            disabled={!canStart}
            onClick={() => startMutation.mutate(activeWorkdir)}
          >
            시작
          </button>

          <button
            className={cn(
              "button runtime-action-button",
              canStop
                ? "runtime-action-stop-active"
                : "runtime-action-inactive",
            )}
            disabled={!canStop}
            onClick={() => stopMutation.mutate(activeWorkdir)}
          >
            중지
          </button>
        </div>

        <div className="runtime-summary-grid">
          <article className="runtime-summary-item">
            <h4>status</h4>
            <p>{runtimeStateStatus}</p>
          </article>
          <article className="runtime-summary-item">
            <h4>workdir</h4>
            <p>
              {hasWorkdir
                ? activeWorkdir
                : "선택된 워킹 디렉토리 없음"}
            </p>
          </article>
        </div>

        {combinedError ? <p className="runtime-error">{combinedError}</p> : null}
      </div>
    </section>
  );
}
