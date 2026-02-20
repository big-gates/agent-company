import { useState, useRef, useEffect } from "react";
import { useMutation } from "@tanstack/react-query";
import type { Agent } from "@/features/agent-management/model/types";
import { useTerminalStore } from "@/features/agent-management/store/terminal-store";
import {
  cancelRuntimeCommand,
  sendRuntimeCommand,
} from "@/features/runtime-control/api/runtime-api";
import { useRuntimeControlStore } from "@/features/runtime-control/store/runtime-control-store";
import { cn } from "@/shared/utils/cn";

type AgentWindowProps = {
  agent: Agent;
  logs: string[];
  embedded?: boolean;
};

const COMMAND_DONE_MARKERS = [
  "실행 종료:",
  "실행 실패:",
  "실행 시간 초과:",
  "프로세스 종료 대기 실패:",
  "실행 취소:",
];

function isCommandDoneLine(line: string) {
  return COMMAND_DONE_MARKERS.some((marker) => line.includes(marker));
}

export function AgentWindow({ agent, logs, embedded = false }: AgentWindowProps) {
  const { workdir } = useRuntimeControlStore();
  const {
    updatePosition,
    updateSize,
    openWindows,
    closeWindow,
    zoom,
    appendLog,
    agentBusy,
    setAgentBusy,
    clearAgentBusy,
  } = useTerminalStore();
  const [commandText, setCommandText] = useState("");
  const [isDragging, setIsDragging] = useState(false);
  const [isResizing, setIsResizing] = useState(false);
  const lastSubmitRef = useRef<{ command: string; at: number } | null>(null);
  const scrollRef = useRef<HTMLDivElement>(null);
  const commandInputRef = useRef<HTMLTextAreaElement>(null);
  const busyRequestId = agentBusy[agent.id];
  const isBusy = Boolean(busyRequestId);
  
  const windowState = openWindows[agent.id];
  const position = windowState?.position || { x: 100, y: 100 };
  const size = windowState?.size || { width: 400, height: 450 };

  useEffect(() => {
    if (scrollRef.current) {
      scrollRef.current.scrollTop = scrollRef.current.scrollHeight;
    }
  }, [logs]);

  useEffect(() => {
    const input = commandInputRef.current;
    if (!input) {
      return;
    }

    input.style.height = "0px";
    input.style.height = `${Math.max(70, input.scrollHeight)}px`;
  }, [commandText]);

  useEffect(() => {
    if (!isBusy || logs.length === 0) {
      return;
    }

    const latest = logs[logs.length - 1] ?? "";
    if (!isCommandDoneLine(latest)) {
      return;
    }

    clearAgentBusy(agent.id);
  }, [agent.id, clearAgentBusy, isBusy, logs]);

  const handleTerminalWheelCapture = (event: React.WheelEvent<HTMLDivElement>) => {
    if (!embedded) {
      return;
    }

    const element = event.currentTarget;
    const epsilon = 1;
    const hasVerticalScrollbar = element.scrollHeight - element.clientHeight > epsilon;
    const hasHorizontalScrollbar = element.scrollWidth - element.clientWidth > epsilon;

    if (hasVerticalScrollbar || hasHorizontalScrollbar) {
      event.stopPropagation();
    }
  };

  const commandMutation = useMutation({
    mutationFn: (command: string) =>
      sendRuntimeCommand(workdir, agent.id, agent.type, command),
    onSuccess: (response) => {
      setAgentBusy(agent.id, response.requestId);
      appendLog(agent.id, `[system] command accepted (${response.requestId})`);
      setCommandText("");
    },
    onError: (error) => {
      clearAgentBusy(agent.id);
      const message = error instanceof Error ? error.message : "명령 전송 실패";
      appendLog(agent.id, `[error] ${message}`);
    },
  });
  const cancelMutation = useMutation({
    mutationFn: (requestId: string) =>
      cancelRuntimeCommand(workdir, agent.id, requestId),
    onSuccess: (response) => {
      appendLog(agent.id, `[system] 취소 요청 전송 (${response.requestId})`);
    },
    onError: (error) => {
      const message = error instanceof Error ? error.message : "취소 요청 실패";
      appendLog(agent.id, `[error] ${message}`);
    },
  });
  const isWorking = commandMutation.isPending || isBusy;

  const handleSendCommand = () => {
    const trimmed = commandText.trim();
    if (!trimmed) {
      return;
    }

    if (commandMutation.isPending || isBusy) {
      return;
    }

    if (!workdir.trim()) {
      appendLog(agent.id, "[error] 워킹 디렉토리를 먼저 선택해 주세요.");
      return;
    }

    const now = Date.now();
    const last = lastSubmitRef.current;
    if (last && last.command === trimmed && now - last.at < 500) {
      return;
    }
    lastSubmitRef.current = { command: trimmed, at: now };

    commandMutation.mutate(trimmed);
  };

  const handleCancelCommand = () => {
    if (!busyRequestId || !workdir.trim()) {
      return;
    }

    if (cancelMutation.isPending) {
      return;
    }

    cancelMutation.mutate(busyRequestId);
  };

  const handleMouseDown = (e: React.MouseEvent) => {
    if ((e.target as HTMLElement).closest(".resize-handle")) return;
    
    setIsDragging(true);
    const startX = e.clientX;
    const startY = e.clientY;
    const initialPos = { ...position };

    const handleMouseMove = (moveEvent: MouseEvent) => {
      const dx = (moveEvent.clientX - startX) / zoom;
      const dy = (moveEvent.clientY - startY) / zoom;

      updatePosition(agent.id, {
        x: initialPos.x + dx,
        y: initialPos.y + dy,
      });
    };

    const handleMouseUp = () => {
      setIsDragging(false);
      document.removeEventListener("mousemove", handleMouseMove);
      document.removeEventListener("mouseup", handleMouseUp);
    };

    document.addEventListener("mousemove", handleMouseMove, { passive: true });
    document.addEventListener("mouseup", handleMouseUp);
  };

  const handleResizeMouseDown = (e: React.MouseEvent) => {
    e.stopPropagation();
    setIsResizing(true);
    const startX = e.clientX;
    const startY = e.clientY;
    const initialSize = { ...size };

    const handleMouseMove = (moveEvent: MouseEvent) => {
      const dx = (moveEvent.clientX - startX) / zoom;
      const dy = (moveEvent.clientY - startY) / zoom;

      updateSize(agent.id, {
        width: Math.max(300, initialSize.width + dx),
        height: Math.max(200, initialSize.height + dy),
      });
    };

    const handleMouseUp = () => {
      setIsResizing(false);
      document.removeEventListener("mousemove", handleMouseMove);
      document.removeEventListener("mouseup", handleMouseUp);
    };

    document.addEventListener("mousemove", handleMouseMove, { passive: true });
    document.addEventListener("mouseup", handleMouseUp);
  };

  if (!embedded && !windowState?.isOpen) return null;

  return (
    <div
      className={cn(
        "agent-window",
        embedded && "agent-window-embedded",
        !embedded && isDragging && "dragging",
      )}
      style={{ 
        transform: embedded ? "none" : `translate(${position.x}px, ${position.y}px)`,
        width: embedded ? "100%" : `${size.width}px`,
        height: embedded ? "100%" : `${size.height}px`,
        transition: (isDragging || isResizing) 
          ? "transform 0.12s ease-out, width 0.12s ease-out, height 0.12s ease-out" 
          : "transform 0.2s ease, width 0.2s ease, height 0.2s ease",
        willChange: "transform, width, height",
        zIndex: embedded ? "auto" : (isDragging || isResizing) ? 1000 : 10,
        display: "flex",
        flexDirection: "column",
        userSelect: (isDragging && !embedded) ? "none" : "auto",
        backgroundColor: "var(--ac-ref-color-white, #fff)",
      }}
    >
      <header className="window-header" onMouseDown={embedded ? undefined : handleMouseDown}>
        <span className="window-title">{agent.displayName} ({agent.roleName})</span>
        {!embedded ? (
          <button className="close-terminal" onClick={() => closeWindow(agent.id)}>×</button>
        ) : null}
      </header>
      
      <div
        className="window-terminal"
        ref={scrollRef}
        style={{ flex: 1, minHeight: 0 }}
        onWheelCapture={handleTerminalWheelCapture}
      >
        {logs.map((log, i) => (
          <div key={i} className="terminal-line">
            {i === logs.length - 1 ? <>{log}<span className="terminal-cursor" /></> : log}
          </div>
        ))}
        {logs.length === 0 && <div className="terminal-line">Waiting for output...</div>}
      </div>

      <div className="window-command-input">
        <div className="row">
          <textarea
            ref={commandInputRef}
            className="inline-input window-command-textarea"
            placeholder={isWorking ? "작업 중... 응답 완료 후 입력 가능" : "명령어 입력..."}
            value={commandText}
            onChange={(e) => setCommandText(e.target.value)}
            disabled={isWorking}
            onKeyDown={(e) => {
              if (e.key !== "Enter" || e.shiftKey) {
                return;
              }

              if (e.nativeEvent.isComposing || e.nativeEvent.keyCode === 229) {
                return;
              }

              e.preventDefault();
              handleSendCommand();
            }}
            rows={3}
          />
          {isWorking ? (
            <button
              className={cn("button", "danger", cancelMutation.isPending && "is-working")}
              style={{ padding: "4px 12px" }}
              onClick={handleCancelCommand}
              disabled={cancelMutation.isPending || !busyRequestId || !workdir.trim()}
            >
              {cancelMutation.isPending
                ? "Cancelling"
                : busyRequestId
                  ? "취소"
                  : "Starting"}
            </button>
          ) : (
            <button 
              className="button"
              style={{ padding: "4px 12px" }}
              onClick={handleSendCommand} 
              disabled={!workdir.trim()}
            >
              Send
            </button>
          )}
        </div>
      </div>

      {!embedded ? (
        <div 
          className="resize-handle"
          onMouseDown={handleResizeMouseDown}
          style={{
            position: "absolute",
            right: "0",
            bottom: "0",
            width: "20px",
            height: "20px",
            cursor: "nwse-resize",
            zIndex: 1001,
          }}
        />
      ) : null}
    </div>
  );
}
