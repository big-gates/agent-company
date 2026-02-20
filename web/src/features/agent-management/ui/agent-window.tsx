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
  const { updatePosition, openWindows, closeWindow } = useTerminalStore();
  const [commandText, setCommandText] = useState("");
  const scrollRef = useRef<HTMLDivElement>(null);
  
  const windowState = openWindows[agent.roleName];
  const position = windowState?.position || { x: 100, y: 100 };

  useEffect(() => {
    if (scrollRef.current) {
      scrollRef.current.scrollTop = scrollRef.current.scrollHeight;
    }
  }, [logs]);

  const commandMutation = useMutation({
    mutationFn: (command: string) =>
      sendRuntimeCommand(workdir, agent.roleName, agent.type, command),
    onSuccess: () => setCommandText(""),
  });

  const handleSendCommand = () => {
    if (commandText.trim()) commandMutation.mutate(commandText);
  };

  const handleMouseDown = (e: React.MouseEvent) => {
    const startX = e.clientX - position.x;
    const startY = e.clientY - position.y;

    const handleMouseMove = (moveEvent: MouseEvent) => {
      updatePosition(agent.roleName, {
        x: moveEvent.clientX - startX,
        y: moveEvent.clientY - startY,
      });
    };

    const handleMouseUp = () => {
      document.removeEventListener("mousemove", handleMouseMove);
      document.removeEventListener("mouseup", handleMouseUp);
    };

    document.addEventListener("mousemove", handleMouseMove);
    document.addEventListener("mouseup", handleMouseUp);
  };

  if (!windowState?.isOpen) return null;

  return (
    <div 
      className="agent-window" 
      style={{ transform: `translate(${position.x}px, ${position.y}px)` }}
    >
      <header className="window-header" onMouseDown={handleMouseDown}>
        <span className="window-title">{agent.displayName} ({agent.roleName})</span>
        <button className="close-terminal" onClick={() => closeWindow(agent.roleName)}>×</button>
      </header>
      
      <div className="window-terminal" ref={scrollRef}>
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
            disabled={commandMutation.isPending}
          >
            Send
          </button>
        </div>
      </div>
    </div>
  );
}
