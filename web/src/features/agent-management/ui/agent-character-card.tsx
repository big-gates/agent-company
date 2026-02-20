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

function getErrorMessage(error: unknown) {
  if (error instanceof Error) {
    return error.message;
  }

  return "명령 전송에 실패했습니다.";
}

export function AgentCharacterCard({ agent, latestEvent }: AgentCharacterCardProps) {
  const queryClient = useQueryClient();
  const { workdir } = useRuntimeControlStore();
  const openTerminal = useTerminalStore((state) => state.openTerminal);

  const [isEditingRole, setEditingRole] = useState(false);
  const [newRole, setNewRole] = useState(agent.roleName);
  const [isCommandOpen, setCommandOpen] = useState(false);
  const [commandInput, setCommandInput] = useState("");
  const [commandError, setCommandError] = useState("");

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

  const commandMutation = useMutation({
    mutationFn: async (input: string) => {
      const normalizedWorkdir = workdir.trim();
      if (!normalizedWorkdir) {
        throw new Error("먼저 Runtime Control에서 Working Directory를 설정해 주세요.");
      }

      return await sendRuntimeCommand(normalizedWorkdir, agent.id, agent.type, input);
    },
    onSuccess: () => {
      setCommandError("");
      setCommandInput("");
      openTerminal(agent.id);
    },
    onError: (error) => {
      setCommandError(getErrorMessage(error));
    },
  });

  const handleUpdateRole = () => {
    if (newRole.trim() && newRole !== agent.roleName) {
      updateMutation.mutate(newRole);
    } else {
      setEditingRole(false);
    }
  };

  const handleSendCommand = () => {
    const normalized = commandInput.trim();
    if (!normalized) {
      setCommandError("명령을 입력해 주세요.");
      return;
    }

    commandMutation.mutate(normalized);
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
                if (event.key === "Enter") {
                  handleUpdateRole();
                }
                if (event.key === "Escape") {
                  setEditingRole(false);
                }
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

        {isCommandOpen ? (
          <div className="command-panel">
            <input
              className="inline-input"
              placeholder={`예: ${agent.type === "codex" ? "버그 원인 분석해줘" : "args: --help"}`}
              value={commandInput}
              onChange={(event) => {
                setCommandInput(event.target.value);
                setCommandError("");
              }}
              onKeyDown={(event) => {
                if (event.key === "Enter") {
                  handleSendCommand();
                }
              }}
            />
            <button
              className="button"
              disabled={commandMutation.isPending}
              onClick={handleSendCommand}
            >
              {commandMutation.isPending ? "전송 중..." : "명령 전송"}
            </button>
            {commandError ? <p className="runtime-error">{commandError}</p> : null}
            <p className="command-hint">
              기본: 프롬프트 문자열 전달, 고급: <code>args:</code> 접두어로 CLI 인자 직접 전달
            </p>
          </div>
        ) : null}
      </div>

      <div className="character-actions">
        <button
          className="icon-button"
          title="터미널 출력 보기"
          onClick={() => openTerminal(agent.id)}
        >
          🖥️
        </button>
        <button
          className="icon-button"
          title="직접 명령 하사"
          onClick={() => setCommandOpen((prev) => !prev)}
        >
          💬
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
