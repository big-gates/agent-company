import { useState, useRef, useEffect } from "react";
import { useMutation } from "@tanstack/react-query";
import type { Agent } from "@/features/agent-management/model/types";
import { useTerminalStore } from "@/features/agent-management/store/terminal-store";
import { sendRuntimeCommand } from "@/features/runtime-control/api/runtime-api";
import { useRuntimeControlStore } from "@/features/runtime-control/store/runtime-control-store";
import { cn } from "@/shared/utils/cn";

type AgentWindowProps = {
  agent: Agent;
  logs: string[];
};

export function AgentWindow({ agent, logs }: AgentWindowProps) {
  const { workdir } = useRuntimeControlStore();
  const { updatePosition, updateSize, openWindows, closeWindow, zoom, appendLog } = useTerminalStore();
  const [commandText, setCommandText] = useState("");
  const [isDragging, setIsDragging] = useState(false);
  const [isResizing, setIsResizing] = useState(false);
  const scrollRef = useRef<HTMLDivElement>(null);
  
  const windowState = openWindows[agent.id];
  const position = windowState?.position || { x: 100, y: 100 };
  const size = windowState?.size || { width: 400, height: 450 };

  useEffect(() => {
    if (scrollRef.current) {
      scrollRef.current.scrollTop = scrollRef.current.scrollHeight;
    }
  }, [logs]);

  const commandMutation = useMutation({
    mutationFn: (command: string) =>
      sendRuntimeCommand(workdir, agent.id, agent.type, command),
    onSuccess: (response, command) => {
      appendLog(
        agent.id,
        `[system] command accepted (${response.requestId}): ${command}`,
      );
      setCommandText("");
    },
    onError: (error) => {
      const message = error instanceof Error ? error.message : "명령 전송 실패";
      appendLog(agent.id, `[error] ${message}`);
    },
  });

  const handleSendCommand = () => {
    const trimmed = commandText.trim();
    if (!trimmed) {
      return;
    }

    if (!workdir.trim()) {
      appendLog(agent.id, "[error] 워킹 디렉토리를 먼저 선택해 주세요.");
      return;
    }

    commandMutation.mutate(trimmed);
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

  if (!windowState?.isOpen) return null;

  return (
    <div 
      className={cn("agent-window", isDragging && "dragging")}
      style={{ 
        transform: `translate(${position.x}px, ${position.y}px)`,
        width: `${size.width}px`,
        height: `${size.height}px`,
        transition: (isDragging || isResizing) 
          ? "transform 0.12s ease-out, width 0.12s ease-out, height 0.12s ease-out" 
          : "transform 0.2s ease, width 0.2s ease, height 0.2s ease",
        willChange: "transform, width, height",
        zIndex: (isDragging || isResizing) ? 1000 : 10,
        display: "flex",
        flexDirection: "column",
        userSelect: isDragging ? "none" : "auto",
        backgroundColor: "#fff",
      }}
    >
      <header className="window-header" onMouseDown={handleMouseDown}>
        <span className="window-title">{agent.displayName} ({agent.roleName})</span>
        <button className="close-terminal" onClick={() => closeWindow(agent.id)}>×</button>
      </header>
      
      <div className="window-terminal" ref={scrollRef} style={{ flex: 1 }}>
        {logs.map((log, i) => (
          <div key={i} className="terminal-line">
            {i === logs.length - 1 ? <>{log}<span className="terminal-cursor" /></> : log}
          </div>
        ))}
        {logs.length === 0 && <div className="terminal-line">Waiting for output...</div>}
      </div>

      <div className="window-command-input">
        <div className="row">
          <input 
            className="inline-input"
            placeholder="명령어 입력..."
            value={commandText}
            onChange={(e) => setCommandText(e.target.value)}
            onKeyDown={(e) => e.key === "Enter" && handleSendCommand()}
          />
          <button 
            className="button" 
            style={{ padding: "4px 12px" }}
            onClick={handleSendCommand} 
            disabled={commandMutation.isPending || !workdir.trim()}
          >
            Send
          </button>
        </div>
      </div>

      {/* Resize Handle */}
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
    </div>
  );
}
