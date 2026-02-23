import { useEffect, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import {
  getRuntimeOperatingMode,
  getRuntimeSettings,
  getRuntimeStatus,
  getRuntimeWebSocketUrl,
  initRuntime,
  saveRuntimeSettings,
  saveRuntimeOperatingMode,
  type ResetMode,
} from "@/features/runtime-control/api/runtime-api";
import type {
  RuntimeOperatingMode,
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
type RagProgressStatus = "idle" | "installing" | "indexing" | "ready" | "failed";

const RAG_PROGRESS_LINE_LIMIT = 8;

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

function normalizeLogLine(value: string) {
  return value.replace(/\s+/g, " ").trim();
}

function isRagProgressLine(value: string) {
  const line = value.toLowerCase();
  return (
    line.includes("[rag-reindex]") ||
    line.includes("rag 로컬 임베딩") ||
    line.includes("sentence-transformers") ||
    line.includes("bge-m3") ||
    line.includes("huggingface") ||
    line.includes("reindex") ||
    line.includes("인덱") ||
    line.includes("다운로드") ||
    line.includes("download") ||
    line.includes("install")
  );
}

function nextRagProgressStatus(
  line: string,
  previous: RagProgressStatus,
): RagProgressStatus {
  const normalized = line.toLowerCase();

  if (
    normalized.includes("[rag-reindex] 실패") ||
    normalized.includes("설치 실패") ||
    normalized.includes("failed") ||
    normalized.includes("error")
  ) {
    return "failed";
  }

  if (
    normalized.includes("[rag-reindex] 완료") ||
    normalized.includes("설치 완료") ||
    normalized.includes("인덱싱 완료")
  ) {
    return "ready";
  }

  if (
    normalized.includes("설치 중") ||
    normalized.includes("download") ||
    normalized.includes("install") ||
    normalized.includes("resolve") ||
    normalized.includes("build")
  ) {
    return "installing";
  }

  if (isRagProgressLine(normalized)) {
    return "indexing";
  }

  return previous;
}

function mergeRagProgressLine(lines: string[], rawLine: string) {
  const normalized = normalizeLogLine(rawLine);
  if (!normalized || !isRagProgressLine(normalized)) {
    return lines;
  }

  const next = [normalized, ...lines.filter((line) => line !== normalized)];
  next.splice(RAG_PROGRESS_LINE_LIMIT);
  return next;
}

function inferRagProgressFromSnapshot(snapshot?: RuntimeSnapshot) {
  if (!snapshot) {
    return {
      status: "idle" as RagProgressStatus,
      lines: [] as string[],
    };
  }

  const merged = [...snapshot.stderr, ...snapshot.stdout];
  let status: RagProgressStatus = "idle";
  let lines: string[] = [];

  for (const line of merged) {
    lines = mergeRagProgressLine(lines, line);
    status = nextRagProgressStatus(line, status);
  }

  return { status, lines };
}

function patchSnapshotWithLog(
  previous: RuntimeSnapshot,
  payload: { stream: string; line: string },
): RuntimeSnapshot {
  if (payload.stream !== "stdout" && payload.stream !== "stderr") {
    return previous;
  }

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

function getOperatingModeDescription(mode: RuntimeOperatingMode) {
  if (mode === "silicon-valley") {
    return "속도 중심 모드: 저위험 전환은 lead/member 위임 규칙을 우선 적용합니다.";
  }

  return "거버넌스 모드: 품질/승인 통제 중심 전결 규칙을 적용합니다.";
}

function getRagProgressBadgeClass(status: RagProgressStatus) {
  return cn("badge runtime-rag-progress-badge", `is-${status}`);
}

function getRagProgressLabel(status: RagProgressStatus) {
  switch (status) {
    case "installing":
      return "installing";
    case "indexing":
      return "indexing";
    case "ready":
      return "ready";
    case "failed":
      return "failed";
    default:
      return "idle";
  }
}

export function RuntimeControlPanel({
  className,
  workdir,
  onClose,
}: RuntimeControlPanelProps) {
  const queryClient = useQueryClient();
  const { workdir: selectedWorkdir, workdirs } = useRuntimeControlStore();

  const activeWorkdir = (workdir ?? selectedWorkdir).trim();
  const hasWorkdir = activeWorkdir.length > 0;
  const runtimeQueryKey = queryKeys.runtime.status(
    hasWorkdir ? activeWorkdir : "empty",
  );
  const operatingModeQueryKey = queryKeys.runtime.operatingMode(
    hasWorkdir ? activeWorkdir : "empty",
  );

  const [socketStatus, setSocketStatus] = useState<SocketStatus>("disconnected");
  const [socketError, setSocketError] = useState("");
  const [directiveAutoApproveDraft, setDirectiveAutoApproveDraft] = useState(false);
  const [ragProgressStatus, setRagProgressStatus] = useState<RagProgressStatus>("idle");
  const [ragProgressLines, setRagProgressLines] = useState<string[]>([]);

  const runtimeStatusQuery = useQuery({
    queryKey: runtimeQueryKey,
    queryFn: () => getRuntimeStatus(activeWorkdir),
    enabled: hasWorkdir,
    refetchInterval: false,
  });
  const operatingModeQuery = useQuery({
    queryKey: operatingModeQueryKey,
    queryFn: () => getRuntimeOperatingMode(activeWorkdir),
    enabled: hasWorkdir,
    staleTime: 30_000,
    refetchOnWindowFocus: false,
  });
  const runtimeSettingsQuery = useQuery({
    queryKey: ["runtime", "settings"],
    queryFn: getRuntimeSettings,
    staleTime: 30_000,
    refetchOnWindowFocus: false,
  });

  useEffect(() => {
    setRagProgressStatus("idle");
    setRagProgressLines([]);
  }, [activeWorkdir]);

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

        if (parsed.type === "runtime:snapshot") {
          const snapshot = parsed.payload;
          if (!snapshot.workdir) {
            return;
          }

          queryClient.setQueryData(queryKeys.runtime.status(snapshot.workdir), snapshot);
          if (snapshot.workdir === activeWorkdir) {
            const inferred = inferRagProgressFromSnapshot(snapshot);
            setRagProgressStatus(inferred.status);
            setRagProgressLines(inferred.lines);
          }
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

          const normalizedLine = normalizeLogLine(parsed.payload.line);
          if (isRagProgressLine(normalizedLine)) {
            setRagProgressLines((previous) =>
              mergeRagProgressLine(previous, normalizedLine),
            );
            setRagProgressStatus((previous) =>
              nextRagProgressStatus(normalizedLine, previous),
            );
          }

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
  }, [activeWorkdir, hasWorkdir, queryClient]);

  useEffect(() => {
    const inferred = inferRagProgressFromSnapshot(runtimeStatusQuery.data);
    if (!inferred.lines.length && inferred.status === "idle") {
      return;
    }
    setRagProgressStatus(inferred.status);
    setRagProgressLines(inferred.lines);
  }, [runtimeStatusQuery.data]);

  const refreshStatus = async () => {
    if (!hasWorkdir) {
      return;
    }

    await queryClient.invalidateQueries({ queryKey: runtimeQueryKey });
  };

  const [resetDialogOpen, setResetDialogOpen] = useState(false);

  const initMutation = useMutation({
    mutationFn: (input: { workdir: string; resetMode?: ResetMode }) =>
      initRuntime(input.workdir, { resetMode: input.resetMode }),
    onSuccess: () => {
      setResetDialogOpen(false);
      refreshStatus();
    },
  });
  const modeMutation = useMutation({
    mutationFn: saveRuntimeOperatingMode,
    onSuccess: async (saved) => {
      queryClient.setQueryData(operatingModeQueryKey, saved);
      if (hasWorkdir) {
        await queryClient.invalidateQueries({
          queryKey: queryKeys.runtime.orgChart(activeWorkdir),
        });
      }
    },
  });
  const executionSettingsMutation = useMutation({
    mutationFn: (directiveAutoApprove: boolean) => {
      const mergedWorkdirs = Array.from(
        new Set(
          [
            ...(runtimeSettingsQuery.data?.workdirs ?? []),
            ...workdirs,
            activeWorkdir,
          ]
            .map((value) => value.trim())
            .filter((value) => value.length > 0),
        ),
      );
      const workdirToSave =
        runtimeSettingsQuery.data?.workdir?.trim() ||
        activeWorkdir ||
        mergedWorkdirs[0] ||
        null;

      return saveRuntimeSettings({
        workdir: workdirToSave,
        workdirs: mergedWorkdirs,
        execution: {
          directiveAutoApprove,
        },
      });
    },
    onSuccess: (saved) => {
      queryClient.setQueryData(["runtime", "settings"], saved);
      setDirectiveAutoApproveDraft(saved.execution.directiveAutoApprove);
    },
  });

  useEffect(() => {
    const loaded = runtimeSettingsQuery.data?.execution.directiveAutoApprove;
    if (typeof loaded !== "boolean") {
      return;
    }
    setDirectiveAutoApproveDraft(loaded);
  }, [runtimeSettingsQuery.data?.execution.directiveAutoApprove]);

  const isMutating = initMutation.isPending;

  const combinedError =
    socketError ||
    getErrorMessage(runtimeSettingsQuery.error) ||
    getErrorMessage(operatingModeQuery.error) ||
    getErrorMessage(runtimeStatusQuery.error) ||
    getErrorMessage(initMutation.error) ||
    getErrorMessage(modeMutation.error) ||
    getErrorMessage(executionSettingsMutation.error) ||
    "";

  const runtimeStateStatus = formatRuntimeStatus(
    runtimeStatusQuery.data?.runtimeState?.status,
  );
  const ragProgressLabel = getRagProgressLabel(ragProgressStatus);
  const isInitialized = runtimeStatusQuery.data?.initialized ?? false;
  const operatingMode = operatingModeQuery.data?.operatingMode ?? "governed";
  const canChangeMode =
    hasWorkdir &&
    isInitialized &&
    !modeMutation.isPending &&
    !initMutation.isPending;
  const availableModes = operatingModeQuery.data?.availableModes ?? [
    "governed",
    "silicon-valley",
  ];

  const handleInitialize = () => {
    if (!hasWorkdir) {
      return;
    }

    if (!isInitialized) {
      initMutation.mutate({ workdir: activeWorkdir, resetMode: "none" });
      return;
    }

    setResetDialogOpen(true);
  };

  const handleResetConfirm = (mode: "soft" | "hard") => {
    if (!hasWorkdir) return;
    initMutation.mutate({ workdir: activeWorkdir, resetMode: mode });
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
        </div>

        {resetDialogOpen && (
          <div className="reset-mode-dialog">
            <p className="reset-mode-dialog-title">재초기화 방식을 선택하세요</p>
            <div className="reset-mode-dialog-options">
              <div className="reset-mode-option">
                <strong>소프트 리셋</strong>
                <span>에이전트 기록(history)과 RAG 인덱스를 유지하고 템플릿만 갱신합니다.</span>
                <button
                  className="button secondary"
                  disabled={isMutating}
                  onClick={() => handleResetConfirm("soft")}
                >
                  소프트 리셋
                </button>
              </div>
              <div className="reset-mode-option">
                <strong>하드 리셋</strong>
                <span>.agentCompany 전체를 삭제하고 완전히 새로 시작합니다.</span>
                <button
                  className="button danger"
                  disabled={isMutating}
                  onClick={() => handleResetConfirm("hard")}
                >
                  하드 리셋
                </button>
              </div>
            </div>
            <button
              className="button secondary reset-mode-cancel"
              disabled={isMutating}
              onClick={() => setResetDialogOpen(false)}
            >
              취소
            </button>
          </div>
        )}

        <p className="runtime-mode-meta">
          런타임은 workdir 단위로 자동 시작되며 상시 병렬 운영됩니다.
        </p>

        <div className="runtime-rag-progress">
          <div className="runtime-rag-progress-header">
            <h4>RAG Download / Reindex</h4>
            <span className={getRagProgressBadgeClass(ragProgressStatus)}>
              {ragProgressLabel}
            </span>
          </div>
          {ragProgressLines.length ? (
            <ul className="runtime-rag-progress-list">
              {ragProgressLines.map((line, index) => (
                <li key={`${index}-${line}`}>{line}</li>
              ))}
            </ul>
          ) : (
            <p className="runtime-rag-progress-empty">
              초기화 시 로컬 임베딩 다운로드 및 인덱싱 진행 로그가 표시됩니다.
            </p>
          )}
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

        <div className="runtime-mode-control">
          <label htmlFor={`runtime-operating-mode-${activeWorkdir || "empty"}`}>
            Operating Mode
          </label>
          <select
            id={`runtime-operating-mode-${activeWorkdir || "empty"}`}
            value={operatingMode}
            disabled={!canChangeMode}
            onChange={(event) => {
              const nextMode = event.target.value as RuntimeOperatingMode;
              if (!hasWorkdir || nextMode === operatingMode) {
                return;
              }

              modeMutation.mutate({
                workdir: activeWorkdir,
                operatingMode: nextMode,
              });
            }}
          >
            {availableModes.map((mode) => (
              <option key={mode} value={mode}>
                {mode}
              </option>
            ))}
          </select>
          <p className="runtime-mode-description">
            {getOperatingModeDescription(operatingMode)}
          </p>
          {!isInitialized ? (
            <p className="runtime-mode-warning">
              운영 모드 변경은 Runtime 초기화 후 사용할 수 있습니다.
            </p>
          ) : null}
        </div>

        <div className="runtime-mode-control">
          <label htmlFor={`runtime-directive-auto-approve-${activeWorkdir || "empty"}`}>
            Directive Auto Approve
          </label>
          <label className="runtime-toggle-row">
            <input
              id={`runtime-directive-auto-approve-${activeWorkdir || "empty"}`}
              type="checkbox"
              checked={directiveAutoApproveDraft}
              disabled={!hasWorkdir || executionSettingsMutation.isPending}
              onChange={(event) =>
                setDirectiveAutoApproveDraft(event.target.checked)
              }
            />
            <span>
              활성화 시 directive 등록 시 승인 이벤트를 자동 생성합니다.
            </span>
          </label>
          <div className="runtime-button-row">
            <button
              type="button"
              className="button secondary"
              disabled={!hasWorkdir || executionSettingsMutation.isPending}
              onClick={() =>
                executionSettingsMutation.mutate(directiveAutoApproveDraft)
              }
            >
              {executionSettingsMutation.isPending ? "저장 중..." : "저장"}
            </button>
          </div>
          <p className="runtime-mode-description">
            OFF 상태에서는 Team Capacity의 Approval Inbox에서 수동으로 승인 이벤트를 생성하세요.
          </p>
        </div>

        {combinedError ? <p className="runtime-error">{combinedError}</p> : null}
      </div>
    </section>
  );
}
