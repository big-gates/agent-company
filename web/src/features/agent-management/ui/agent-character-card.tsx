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
  const toggleWindow = useTerminalStore((state) => state.toggleWindow);

  const [isEditingRole, setEditingRole] = useState(false);
  const [newRole, setNewRole] = useState(agent.roleName);

  const theme = AGENT_THEMES[agent.type];
  const isActive = !!latestEvent;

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
      className={cn("agent-character-card", isActive && "is-active")}
      style={{ "--theme-color": theme.color } as any}
    >
      <div className="character-avatar" style={{ backgroundColor: theme.bg }}>
        <span className="character-icon">{theme.icon}</span>
        <div
          className={cn("status-indicator", isActive ? "online" : "offline")}
          title={isActive ? "Working" : "Idle"}
        />
      </div>

      <div className="character-info">
        <div className="character-header">
          <h4 className="character-name">{agent.displayName}</h4>
          <span
            className="badge character-type"
            style={{ background: theme.bg, color: theme.color }}
          >
            {agent.type}
          </span>
        </div>

        {isEditingRole ? (
          <div className="role-edit-field">
            <input
              autoFocus
              className="inline-input"
              value={newRole}
              onChange={(event) => setNewRole(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") handleUpdateRole();
                if (event.key === "Escape") setEditingRole(false);
              }}
            />
            <button className="icon-button save" onClick={handleUpdateRole}>
              ✅
            </button>
          </div>
        ) : (
          <p
            className="character-role"
            onClick={() => setEditingRole(true)}
            title="역할 클릭하여 수정"
          >
            <span className="role-label">Role:</span> {agent.roleName}
          </p>
        )}

        {latestEvent ? (
          <div className="activity-bubble">
            <span className="activity-stage">{latestEvent.stage}</span>
            <p className="activity-message">{latestEvent.message}</p>
          </div>
        ) : (
          <p className="character-goal">{agent.primaryGoal}</p>
        )}
      </div>

      <div className="character-actions">
        <button
          className="icon-button"
          title="터미널 창 열기"
          onClick={() => toggleWindow(agent.roleName, { x: 450 + Math.random() * 50, y: 50 + Math.random() * 50 })}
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
        >
          🗑️
        </button>
      </div>
    </article>
  );
}
