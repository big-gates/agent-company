import { useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";

import { deleteAgent, updateAgent } from "@/features/agent-management/api/agents-api";
import type { Agent, AgentType } from "@/features/agent-management/model/types";
import { useTerminalStore } from "@/features/agent-management/store/terminal-store";
import { AgentWindow } from "@/features/agent-management/ui/agent-window";
import type { RuntimeEvent } from "@/features/runtime-control/model/runtime-types";
import { useRuntimeControlStore } from "@/features/runtime-control/store/runtime-control-store";
import { queryKeys } from "@/shared/api/query-keys";
import { cn } from "@/shared/utils/cn";

type AgentCharacterCardProps = {
  agent: Agent;
  latestEvent?: RuntimeEvent;
  branchColor?: string;
  isReceivingReport?: boolean;
};

const AGENT_THEMES: Record<AgentType, { color: string; icon: string; bg: string }> = {
  claude: {
    color: "var(--ac-component-agent-type-claude-color, var(--ac-ref-color-purple500, #8b5cf6))",
    icon: "🟣",
    bg: "var(--ac-component-agent-type-claude-bg, var(--ac-ref-color-purple50, #f5f3ff))",
  },
  gemini: {
    color: "var(--ac-component-agent-type-gemini-color, var(--ac-ref-color-blue500, #3b82f6))",
    icon: "🔵",
    bg: "var(--ac-component-agent-type-gemini-bg, var(--ac-ref-color-blue50, #eff6ff))",
  },
  codex: {
    color: "var(--ac-component-agent-type-codex-color, var(--ac-ref-color-green500, #10b981))",
    icon: "🟢",
    bg: "var(--ac-component-agent-type-codex-bg, var(--ac-ref-color-green50, #ecfdf5))",
  },
};

type ResizeCorner = "nw" | "ne" | "sw" | "se";

const MIN_CARD_WIDTH = 250;
const MIN_CARD_HEIGHT = 150;
const DEFAULT_CARD_SIZE = { width: 453, height: 553 };

export function AgentCharacterCard({ agent, latestEvent, branchColor, isReceivingReport }: AgentCharacterCardProps) {
  const queryClient = useQueryClient();
  const { workdir } = useRuntimeControlStore();
  const { toggleWindow, agentPositions, updateAgentPosition, agentSizes, updateAgentSize, zoom, openWindows } = useTerminalStore();

  const [isEditingRole, setEditingRole] = useState(false);
  const [newRole, setNewRole] = useState(agent.roleName);
  const [isDragging, setIsDragging] = useState(false);
  const [isResizing, setIsResizing] = useState(false);

  const theme = AGENT_THEMES[agent.type];
  const isActive = !!latestEvent;
  const position = agentPositions[agent.id] || { x: 0, y: 0 };
  const size = agentSizes[agent.id] || DEFAULT_CARD_SIZE;
  const logs = openWindows[agent.id]?.logs ?? [];

  const handleMouseDown = (e: React.MouseEvent) => {
    if (isEditingRole) return;
    if ((e.target as HTMLElement).closest(".icon-button")) return;
    if ((e.target as HTMLElement).closest(".resize-handle")) return;
    if ((e.target as HTMLElement).closest(".agent-window")) return;
    e.preventDefault();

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

  const handleResizeMouseDown = (e: React.MouseEvent, corner: ResizeCorner) => {
    e.stopPropagation();
    setIsResizing(true);
    const startX = e.clientX;
    const startY = e.clientY;
    const initialSize = { ...size };
    const initialPos = { ...position };

    const handleMouseMove = (moveEvent: MouseEvent) => {
      const dx = (moveEvent.clientX - startX) / zoom;
      const dy = (moveEvent.clientY - startY) / zoom;

      let nextWidth = initialSize.width;
      let nextHeight = initialSize.height;
      const nextPos = { ...initialPos };

      if (corner === "se") {
        nextWidth = initialSize.width + dx;
        nextHeight = initialSize.height + dy;
      } else if (corner === "sw") {
        nextWidth = initialSize.width - dx;
        nextHeight = initialSize.height + dy;
        nextPos.x = initialPos.x + dx;
      } else if (corner === "ne") {
        nextWidth = initialSize.width + dx;
        nextHeight = initialSize.height - dy;
        nextPos.y = initialPos.y + dy;
      } else {
        nextWidth = initialSize.width - dx;
        nextHeight = initialSize.height - dy;
        nextPos.x = initialPos.x + dx;
        nextPos.y = initialPos.y + dy;
      }

      const clampedWidth = Math.max(MIN_CARD_WIDTH, nextWidth);
      const clampedHeight = Math.max(MIN_CARD_HEIGHT, nextHeight);

      if ((corner === "sw" || corner === "nw") && clampedWidth !== nextWidth) {
        nextPos.x -= clampedWidth - nextWidth;
      }

      if ((corner === "nw" || corner === "ne") && clampedHeight !== nextHeight) {
        nextPos.y -= clampedHeight - nextHeight;
      }

      updateAgentSize(agent.id, {
        width: clampedWidth,
        height: clampedHeight,
      });

      updateAgentPosition(agent.id, nextPos);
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
    mutationFn: () => deleteAgent(workdir, agent.id),
    onSuccess: () => {
      void queryClient.invalidateQueries({
        queryKey: queryKeys.agents.list(workdir.trim() || "none"),
      });
    },
  });

  const updateMutation = useMutation({
    mutationFn: (role: string) => updateAgent(workdir, agent.id, { roleName: role }),
    onSuccess: () => {
      void queryClient.invalidateQueries({
        queryKey: queryKeys.agents.list(workdir.trim() || "none"),
      });
      setEditingRole(false);
    },
  });

  const handleUpdateRole = () => {
    if (!workdir.trim()) {
      setEditingRole(false);
      return;
    }

    if (newRole.trim() && newRole !== agent.roleName) {
      updateMutation.mutate(newRole);
    } else {
      setEditingRole(false);
    }
  };

  return (
    <article
      className={cn(
        "agent-character-card", 
        isActive && "is-active", 
        isDragging && "dragging",
        isReceivingReport && "receiving-report"
      )}
      onMouseDown={handleMouseDown}
      onDragStart={(event) => event.preventDefault()}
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
        backgroundColor: "var(--ac-component-dashboard-card-bg, rgba(30, 41, 59, 0.6))",
        backdropFilter: "blur(20px)",
        borderRadius: "20px",
        border: `1px solid ${isActive ? theme.color : "rgba(255, 255, 255, 0.05)"}`,
        boxShadow: isActive 
          ? `0 0 30px ${theme.color}33, 0 10px 40px rgba(0, 0, 0, 0.4)`
          : "0 10px 40px rgba(0, 0, 0, 0.3)",
        padding: "20px",
        gap: "16px",
      } as any}
    >
      {/* 부서별 액센트 바 */}
      {branchColor && (
        <div 
          style={{ 
            position: "absolute", 
            left: 0, 
            top: "20px", 
            bottom: "20px", 
            width: "4px", 
            backgroundColor: branchColor, 
            borderRadius: "0 4px 4px 0",
            boxShadow: `0 0 10px ${branchColor}aa`
          }} 
        />
      )}
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "flex-start" }}>
        <div style={{ display: "flex", gap: "14px", alignItems: "center" }}>
          <div className="character-avatar" style={{ backgroundColor: `${theme.color}15`, width: "56px", height: "56px", borderRadius: "14px", border: `1px solid ${theme.color}44` }}>
            <span className="character-icon" style={{ fontSize: "28px" }}>{theme.icon}</span>
            <div
              className={cn("status-indicator", isActive ? "online" : "offline")}
              title={isActive ? "Working" : "Idle"}
              style={{
                width: "14px",
                height: "14px",
                border: "2px solid var(--ac-ref-color-navy950, #020617)",
                backgroundColor: isActive ? theme.color : "var(--ac-ref-color-slate600)",
                boxShadow: isActive ? `0 0 10px ${theme.color}` : "none",
              }}
            />
          </div>
          <div>
            <div style={{ display: "flex", alignItems: "center", gap: "8px" }}>
              <h4
                className="character-name"
                style={{
                  fontSize: "18px",
                  fontWeight: "800",
                  color: "var(--ac-ref-color-slate100, #f1f5f9)",
                  margin: 0,
                  letterSpacing: "-0.5px",
                }}
              >
                {agent.displayName}
              </h4>
              <span
                className="badge"
                style={{ 
                  background: `${theme.color}22`, 
                  color: theme.color, 
                  fontSize: "10px", 
                  padding: "2px 8px", 
                  borderRadius: "6px",
                  fontWeight: "700",
                  textTransform: "uppercase",
                  border: `1px solid ${theme.color}33`
                }}
              >
                {agent.type}
              </span>
              <span
                className="badge"
                style={{
                  background: "rgba(255, 255, 255, 0.1)",
                  color: "var(--ac-ref-color-slate200, #e2e8f0)",
                  fontSize: "10px",
                  padding: "2px 6px",
                  borderRadius: "6px",
                  fontWeight: "700",
                  textTransform: "uppercase",
                  border: "1px solid rgba(255, 255, 255, 0.1)",
                }}
              >
                {agent.orgLevel}
              </span>
            </div>
            {isEditingRole ? (
              <div className="role-edit-field" style={{ marginTop: "4px" }}>
                <input
                  autoFocus
                  className="inline-input"
                  style={{ padding: "2px 6px", fontSize: "12px", userSelect: "text" }}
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
                style={{
                  fontSize: "14px",
                  color: "var(--ac-ref-color-slate200, #e2e8f0)",
                  margin: "4px 0 0",
                  cursor: "pointer",
                  fontWeight: "500",
                }}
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
            onClick={() => toggleWindow(agent.id, { x: 450 + Math.random() * 50, y: 50 + Math.random() * 50 })}
            style={{ width: "28px", height: "28px", borderRadius: "8px" }}
          >
            🖥️
          </button>
          <button
            className="icon-button delete"
            onClick={() => {
              if (!workdir.trim()) {
                return;
              }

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
        <AgentWindow agent={agent} logs={logs} embedded />
      </div>

      <div
        className="resize-handle resize-handle-nw"
        onMouseDown={(event) => handleResizeMouseDown(event, "nw")}
        style={{
          position: "absolute",
          left: "0",
          top: "0",
          width: "20px",
          height: "20px",
          cursor: "nwse-resize",
          zIndex: 20,
        }}
      />

      <div
        className="resize-handle resize-handle-ne"
        onMouseDown={(event) => handleResizeMouseDown(event, "ne")}
        style={{
          position: "absolute",
          right: "0",
          top: "0",
          width: "20px",
          height: "20px",
          cursor: "nesw-resize",
          zIndex: 20,
        }}
      />

      <div
        className="resize-handle resize-handle-sw"
        onMouseDown={(event) => handleResizeMouseDown(event, "sw")}
        style={{
          position: "absolute",
          left: "0",
          bottom: "0",
          width: "20px",
          height: "20px",
          cursor: "nesw-resize",
          zIndex: 20,
        }}
      />

      <div
        className="resize-handle resize-handle-se"
        onMouseDown={(event) => handleResizeMouseDown(event, "se")}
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
