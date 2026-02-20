import { useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";

import { deleteAgent, updateAgent } from "@/features/agent-management/api/agents-api";
import type { Agent, AgentType } from "@/features/agent-management/model/types";
import { useTerminalStore } from "@/features/agent-management/store/terminal-store";
import { sendRuntimeCommand } from "@/features/runtime-control/api/runtime-api";
import type { RuntimeEvent } from "@/features/runtime-control/model/runtime-types";
import { useRuntimeControlStore } from "@/features/runtime-control/store/runtime-control-store";
import { queryKeys } from "@/shared/api/query-keys";
import { cn } from "@/shared/utils/cn";

type AgentCharacterCardProps = {
  agent: Agent;
  latestEvent?: RuntimeEvent;
};

const AGENT_THEMES: Record<AgentType, { color: string; icon: string; bg: string }> = {
  claude: { color: "#8b5cf6", icon: "🟣", bg: "#f5f3ff" },
  gemini: { color: "#3b82f6", icon: "🔵", bg: "#eff6ff" },
  codex: { color: "#10b981", icon: "🟢", bg: "#ecfdf5" },
};

export function AgentCharacterCard({ agent, latestEvent }: AgentCharacterCardProps) {
  const queryClient = useQueryClient();
  const { workdir } = useRuntimeControlStore();
  const { toggleWindow, agentPositions, updateAgentPosition, agentSizes, updateAgentSize, zoom } = useTerminalStore();

  const [isEditingRole, setEditingRole] = useState(false);
  const [newRole, setNewRole] = useState(agent.roleName);
  const [isDragging, setIsDragging] = useState(false);
  const [isResizing, setIsResizing] = useState(false);

  const theme = AGENT_THEMES[agent.type];
  const isActive = !!latestEvent;
  const position = agentPositions[agent.id] || { x: 0, y: 0 };
  const size = agentSizes[agent.id] || { width: 320, height: 180 };

  const handleMouseDown = (e: React.MouseEvent) => {
    if (isEditingRole) return;
    if ((e.target as HTMLElement).closest(".icon-button")) return;
    if ((e.target as HTMLElement).closest(".resize-handle")) return;

    setIsDragging(true);
    const startX = e.clientX;
    const startY = e.clientY;
    const initialPos = { ...position };

    const handleMouseMove = (moveEvent: MouseEvent) => {
      const dx = (moveEvent.clientX - startX) / zoom;
      const dy = (moveEvent.clientY - startY) / zoom;

      updateAgentPosition(agent.id, {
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

      updateAgentSize(agent.id, {
        width: Math.max(250, initialSize.width + dx),
        height: Math.max(150, initialSize.height + dy),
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

  const deleteMutation = useMutation({
    mutationFn: () => deleteAgent(agent.id),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: queryKeys.agents.list() });
    },
  });

  const updateMutation = useMutation({
    mutationFn: (role: string) => updateAgent(agent.id, { roleName: role }),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: queryKeys.agents.list() });
      setEditingRole(false);
    },
  });

  const handleUpdateRole = () => {
    if (newRole.trim() && newRole !== agent.roleName) {
      updateMutation.mutate(newRole);
    } else {
      setEditingRole(false);
    }
  };

  return (
    <article
      className={cn("agent-character-card", isActive && "is-active", isDragging && "dragging")}
      onMouseDown={handleMouseDown}
      style={{ 
        "--theme-color": theme.color,
        position: "absolute",
        left: 0,
        top: 0,
        transform: `translate(${position.x}px, ${position.y}px)`,
        cursor: isDragging ? "grabbing" : "grab",
        transition: (isDragging || isResizing) 
          ? "transform 0.12s ease-out, width 0.12s ease-out, height 0.12s ease-out" 
          : "transform 0.2s ease, box-shadow 0.2s ease, border-color 0.2s ease",
        willChange: "transform, width, height",
        zIndex: (isDragging || isResizing) ? 100 : 1,
        margin: 0,
        width: `${size.width}px`,
        height: `${size.height}px`,
        display: "flex",
        flexDirection: "column",
        userSelect: isDragging ? "none" : "auto",
        backgroundColor: "#fff",
        padding: "16px",
        gap: "12px",
      } as any}
    >
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "flex-start" }}>
        <div style={{ display: "flex", gap: "12px", alignItems: "center" }}>
          <div className="character-avatar" style={{ backgroundColor: theme.bg, width: "48px", height: "48px", borderRadius: "12px" }}>
            <span className="character-icon" style={{ fontSize: "24px" }}>{theme.icon}</span>
            <div
              className={cn("status-indicator", isActive ? "online" : "offline")}
              title={isActive ? "Working" : "Idle"}
              style={{ width: "12px", height: "12px", border: "2px solid #fff" }}
            />
          </div>
          <div>
            <div style={{ display: "flex", alignItems: "center", gap: "6px" }}>
              <h4 className="character-name" style={{ fontSize: "16px", fontWeight: "700", color: "#1e293b", margin: 0 }}>{agent.displayName}</h4>
              <span
                className="badge"
                style={{ 
                  background: theme.bg, 
                  color: theme.color, 
                  fontSize: "10px", 
                  padding: "2px 6px", 
                  borderRadius: "6px",
                  fontWeight: "600",
                  textTransform: "uppercase"
                }}
              >
                {agent.type}
              </span>
            </div>
            {isEditingRole ? (
              <div className="role-edit-field" style={{ marginTop: "4px" }}>
                <input
                  autoFocus
                  className="inline-input"
                  style={{ padding: "2px 6px", fontSize: "12px" }}
                  value={newRole}
                  onChange={(event) => setNewRole(event.target.value)}
                  onKeyDown={(event) => {
                    if (event.key === "Enter") handleUpdateRole();
                    if (event.key === "Escape") setEditingRole(false);
                  }}
                />
                <button className="icon-button save" onClick={handleUpdateRole} style={{ padding: "2px" }}>✅</button>
              </div>
            ) : (
              <p
                className="character-role"
                onClick={() => setEditingRole(true)}
                title="클릭하여 역할 수정"
                style={{ fontSize: "13px", color: "#64748b", margin: "2px 0 0", cursor: "pointer" }}
              >
                {agent.roleName}
              </p>
            )}
          </div>
        </div>

        <div className="character-actions" style={{ flexDirection: "row", gap: "4px" }}>
          <button
            className="icon-button"
            title="터미널 열기"
            onClick={() => toggleWindow(agent.roleName, { x: 450 + Math.random() * 50, y: 50 + Math.random() * 50 })}
            style={{ width: "28px", height: "28px", borderRadius: "8px" }}
          >
            🖥️
          </button>
          <button
            className="icon-button delete"
            onClick={() => {
              if (confirm(`정말 ${agent.displayName} 에이전트를 삭제하시겠습니까?`)) {
                deleteMutation.mutate();
              }
            }}
            disabled={deleteMutation.isPending}
            style={{ width: "28px", height: "28px", borderRadius: "8px" }}
          >
            🗑️
          </button>
        </div>
      </div>

      <div style={{ flex: 1, minHeight: 0, display: "flex", flexDirection: "column" }}>
        {latestEvent ? (
          <div className="activity-bubble" style={{ 
            background: theme.bg, 
            border: "none", 
            borderLeft: `3px solid ${theme.color}`,
            borderRadius: "8px",
            padding: "10px",
            flex: 1,
            display: "flex",
            flexDirection: "column",
            gap: "4px"
          }}>
            <span className="activity-stage" style={{ color: theme.color, fontSize: "11px" }}>{latestEvent.stage}</span>
            <p className="activity-message" style={{ fontSize: "13px", color: "#334155", margin: 0, lineHeight: "1.5", overflowY: "auto" }}>
              {latestEvent.message}
            </p>
          </div>
        ) : (
          <div style={{ 
            background: "#f8fafc", 
            borderRadius: "8px", 
            padding: "10px", 
            flex: 1,
            border: "1px dashed #e2e8f0"
          }}>
            <p className="character-goal" style={{ fontSize: "13px", color: "#94a3b8", fontStyle: "italic", margin: 0 }}>
              {agent.primaryGoal || "설정된 목표가 없습니다."}
            </p>
          </div>
        )}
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
          zIndex: 20,
        }}
      />
    </article>
  );
}

