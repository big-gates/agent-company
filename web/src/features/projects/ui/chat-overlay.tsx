import { useState, useRef, useEffect, useCallback, useMemo } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { Link } from "react-router-dom";
import {
  sendChatMessage,
  getOrchestratorConfig,
  updateOrchestratorConfig,
} from "@/shared/api/project-api";
import type { TaskAssignment } from "@/shared/api/project-api";
import type { DepartmentOverview, AgentType, WsEvent } from "@/shared/types/project-types";
import { useProjectWebSocket } from "@/shared/ui/hooks/use-project-websocket";
import { buildProposalReviewSummary } from "../model/opportunity-metadata";

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

const CHAT_INPUT_MIN_HEIGHT = 56;
const CHAT_INPUT_MAX_HEIGHT = 180;

const ORCHESTRATOR_AGENTS: readonly AgentType[] = [
  "claude",
  "codex",
  "gemini",
] as const;

interface ChatMessage {
  id: string;
  role: "user" | "system" | "progress";
  content: string;
  tasks?: TaskAssignment[];
  reasoning?: string;
  linkTo?: string;
  timestamp: Date;
  progressType?: "started" | "completed" | "failed" | "stdout" | "waiting";
  /** Accumulated activity lines for progress messages */
  activityLog?: string[];
}

interface ChatOverlayProps {
  projectId: string;
  departments: DepartmentOverview[];
  isOpen: boolean;
  onToggle: () => void;
  selectedDeptIds: string[];
  onToggleDept: (deptId: string) => void;
  onClearTargets: () => void;
}

// ---------------------------------------------------------------------------
// Session persistence helpers
// ---------------------------------------------------------------------------

interface StoredMessage {
  id: string;
  role: "user" | "system" | "progress";
  content: string;
  tasks?: TaskAssignment[];
  reasoning?: string;
  linkTo?: string;
  timestamp: string; // ISO string
  progressType?: "started" | "completed" | "failed" | "stdout" | "waiting";
  activityLog?: string[];
}

const MAX_STORED_MESSAGES = 100;

function chatStorageKey(projectId: string): string {
  return `chat-messages:${projectId}`;
}

function loadMessages(projectId: string): ChatMessage[] {
  try {
    const raw = sessionStorage.getItem(chatStorageKey(projectId));
    if (!raw) return [];
    const stored: StoredMessage[] = JSON.parse(raw);
    return stored.map((m) => ({ ...m, timestamp: new Date(m.timestamp) }));
  } catch {
    return [];
  }
}

function saveMessages(projectId: string, messages: ChatMessage[]) {
  try {
    const toStore: StoredMessage[] = messages
      .slice(-MAX_STORED_MESSAGES)
      .map((m) => ({ ...m, timestamp: m.timestamp.toISOString() }));
    sessionStorage.setItem(chatStorageKey(projectId), JSON.stringify(toStore));
  } catch {
    // sessionStorage full or unavailable — silently ignore
  }
}

// ---------------------------------------------------------------------------
// Component
// ---------------------------------------------------------------------------

const PREVIEW_LINES = 3;

function ProgressMessage({ msg }: { msg: ChatMessage }) {
  const [expanded, setExpanded] = useState(false);
  const log = msg.activityLog ?? [];
  const hasLog = log.length > 0;
  const needsExpand = log.length > PREVIEW_LINES;
  const visibleLog = expanded ? log : log.slice(-PREVIEW_LINES);

  const icon =
    msg.progressType === "completed"
      ? "\u2714"
      : msg.progressType === "failed"
        ? "\u26A0"
        : msg.progressType === "waiting"
          ? "\u2753"
          : "\u25B6";

  return (
    <div
      className={`chat-msg chat-msg-progress${msg.progressType ? ` chat-progress-${msg.progressType}` : ""}`}
    >
      <span className="chat-progress-icon">{icon}</span>
      <div className="chat-progress-body">
        <span className="chat-progress-text">{msg.content}</span>
        {hasLog ? (
          <div className="chat-progress-log">
            {needsExpand && !expanded ? (
              <button
                type="button"
                className="chat-progress-expand-btn"
                onClick={() => setExpanded(true)}
              >
                +{String(log.length - PREVIEW_LINES)}개 더 보기
              </button>
            ) : null}
            {visibleLog.map((line, i) => (
              <div key={i} className="chat-progress-log-line">
                {line}
              </div>
            ))}
            {expanded && needsExpand ? (
              <button
                type="button"
                className="chat-progress-expand-btn"
                onClick={() => setExpanded(false)}
              >
                접기
              </button>
            ) : null}
          </div>
        ) : null}
      </div>
    </div>
  );
}

export function ChatOverlay({
  projectId,
  departments,
  isOpen,
  onToggle,
  selectedDeptIds,
  onToggleDept,
  onClearTargets,
}: ChatOverlayProps) {
  const [input, setInput] = useState("");
  const [messages, setMessages] = useState<ChatMessage[]>(() =>
    loadMessages(projectId),
  );
  const [showTargets, setShowTargets] = useState(false);
  const messagesEndRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLTextAreaElement>(null);
  const queryClient = useQueryClient();
  const selectedDeptIdSet = useMemo(
    () => new Set(selectedDeptIds),
    [selectedDeptIds],
  );

  // Orchestrator config
  const orchQuery = useQuery({
    queryKey: ["projects", projectId, "orchestrator"],
    queryFn: () => getOrchestratorConfig(projectId),
    enabled: projectId.length > 0,
    staleTime: 60_000,
  });

  const orchConfig = orchQuery.data;
  const [orchAgentType, setOrchAgentType] = useState<AgentType | null>(null);

  // Sync local orchestrator agent type with server config
  useEffect(() => {
    if (orchConfig && orchAgentType === null) {
      setOrchAgentType(orchConfig.agent_type as AgentType);
    }
  }, [orchConfig, orchAgentType]);

  const orchUpdateMutation = useMutation({
    mutationFn: (agentType: AgentType) =>
      updateOrchestratorConfig(projectId, { agent_type: agentType }),
    onSuccess: () => {
      void queryClient.invalidateQueries({
        queryKey: ["projects", projectId, "orchestrator"],
      });
    },
  });

  function handleOrchAgentChange(agentType: AgentType) {
    setOrchAgentType(agentType);
    orchUpdateMutation.mutate(agentType);
  }

  const isAutoRoute = selectedDeptIds.length === 0;
  const orchEnabled = orchConfig?.enabled ?? true;

  // ---------------------------------------------------------------------------
  // Resolve agent / dept names from IDs
  // ---------------------------------------------------------------------------

  const nameMap = useMemo(() => {
    const agents = new Map<string, string>();
    const depts = new Map<string, string>();
    for (const d of departments) {
      depts.set(d.id, d.name);
      for (const a of d.agents) {
        agents.set(a.id, a.name);
      }
    }
    return { agents, depts };
  }, [departments]);

  // ---------------------------------------------------------------------------
  // WebSocket: real-time task progress → chat messages
  // ---------------------------------------------------------------------------

  // Stable message ID per task — always the same so we can update in-place
  const taskMsgId = useCallback((taskId: string) => `task-progress-${taskId}`, []);

  // Remember task titles so completed/failed can reference them
  const taskTitlesRef = useRef<Map<string, string>>(new Map());

  const handleWsEvent = useCallback(
    (event: WsEvent) => {
      if (event.type === "task:started") {
        const agentName = nameMap.agents.get(event.agentId) ?? "에이전트";
        const title = event.title ?? "작업";
        taskTitlesRef.current.set(event.taskId, title);
        const id = taskMsgId(event.taskId);
        setMessages((prev) => {
          const exists = prev.some((m) => m.id === id);
          const msg: ChatMessage = {
            id,
            role: "progress",
            content: `${agentName}이(가) '${title}' 작업을 시작했어요`,
            timestamp: new Date(),
            progressType: "started",
            activityLog: [],
          };
          return exists
            ? prev.map((m) => (m.id === id ? msg : m))
            : [...prev, msg];
        });
      } else if (event.type === "task:activity") {
        const agentName = event.agentName || (nameMap.agents.get(event.agentId) ?? "에이전트");
        const id = taskMsgId(event.taskId);
        const line = `${agentName}: ${event.message}`;
        setMessages((prev) => {
          const existing = prev.find((m) => m.id === id);
          if (existing) {
            const log = [...(existing.activityLog ?? []), line].slice(-50);
            return prev.map((m) =>
              m.id === id
                ? { ...m, activityLog: log, timestamp: new Date() }
                : m,
            );
          }
          const msg: ChatMessage = {
            id,
            role: "progress",
            content: line,
            timestamp: new Date(),
            progressType: "started",
            activityLog: [line],
          };
          return [...prev, msg];
        });
      } else if (event.type === "task:completed") {
        const agentName = nameMap.agents.get(event.agentId) ?? "에이전트";
        const title = taskTitlesRef.current.get(event.taskId) ?? "작업";
        const summary = event.result?.summary;
        const filesChanged = event.result?.files_changed ?? [];
        const durationSec = event.result?.duration_sec ?? 0;
        const id = taskMsgId(event.taskId);

        // Human-readable header
        let header = `${agentName}이(가) '${title}' 작업을 마쳤어요`;
        const details: string[] = [];
        if (filesChanged.length > 0) {
          details.push(`파일 ${String(filesChanged.length)}개를 수정했어요`);
        }
        if (durationSec > 0) {
          const min = Math.floor(durationSec / 60);
          const sec = Math.round(durationSec % 60);
          details.push(min > 0 ? `${String(min)}분 ${String(sec)}초 걸렸어요` : `${String(sec)}초 걸렸어요`);
        }
        if (details.length > 0) {
          header += ` (${details.join(", ")})`;
        }

        setMessages((prev) => {
          const existing = prev.find((m) => m.id === id);
          const prevLog = [...(existing?.activityLog ?? [])];
          // Push technical summary into log for those who want detail
          if (summary) {
            prevLog.push(`결과: ${summary}`);
          }
          const msg: ChatMessage = {
            id,
            role: "progress",
            content: header,
            timestamp: new Date(),
            progressType: "completed",
            activityLog: prevLog,
          };
          const exists = prev.some((m) => m.id === id);
          return exists
            ? prev.map((m) => (m.id === id ? msg : m))
            : [...prev, msg];
        });
      } else if (event.type === "task:waiting_for_input") {
        const agentName = nameMap.agents.get(event.agentId) ?? "에이전트";
        const id = taskMsgId(event.taskId);
        setMessages((prev) => {
          const existing = prev.find((m) => m.id === id);
          const prevLog = [...(existing?.activityLog ?? [])];
          prevLog.push(`질문: ${event.question}`);
          const opts = event.options ?? [];
          if (opts.length > 0) {
            prevLog.push(`선택지: ${opts.join(" / ")}`);
          }
          const msg: ChatMessage = {
            id,
            role: "progress",
            content: opts.length > 0
              ? `${agentName}이(가) 질문이 있어요: ${event.question}\n선택지: ${opts.join(" | ")}`
              : `${agentName}이(가) 질문이 있어요: ${event.question}`,
            timestamp: new Date(),
            progressType: "waiting",
            activityLog: prevLog,
          };
          const exists = prev.some((m) => m.id === id);
          return exists
            ? prev.map((m) => (m.id === id ? msg : m))
            : [...prev, msg];
        });
      } else if (event.type === "task:failed") {
        const agentName = nameMap.agents.get(event.agentId) ?? "에이전트";
        const title = taskTitlesRef.current.get(event.taskId) ?? "작업";
        const id = taskMsgId(event.taskId);
        setMessages((prev) => {
          const existing = prev.find((m) => m.id === id);
          const prevLog = [...(existing?.activityLog ?? [])];
          if (event.error) {
            prevLog.push(`오류: ${event.error}`);
          }
          const msg: ChatMessage = {
            id,
            role: "progress",
            content: `${agentName}이(가) '${title}' 작업에서 문제가 생겼어요. 다시 시도할 수 있어요.`,
            timestamp: new Date(),
            progressType: "failed",
            activityLog: prevLog,
          };
          const exists = prev.some((m) => m.id === id);
          return exists
            ? prev.map((m) => (m.id === id ? msg : m))
            : [...prev, msg];
        });
      } else if (event.type === "opportunity:detected") {
        const signalSummary = event.signals
          .slice(0, 2)
          .map((signal) => signal.summary)
          .join(" / ");
        const msg: ChatMessage = {
          id: `opportunity-${event.proposal.id}`,
          role: "system",
          content: `새 개발 제안이 감지됐어요: ${event.proposal.title}`,
          reasoning: `${buildProposalReviewSummary(event.proposal)}${signalSummary ? ` · ${signalSummary}` : ""}`,
          linkTo: `/projects/${encodeURIComponent(projectId)}/proposals/${encodeURIComponent(event.proposal.id)}`,
          timestamp: new Date(),
        };
        setMessages((prev) => [...prev, msg]);
      }
    },
    [nameMap, projectId, taskMsgId],
  );

  useProjectWebSocket(projectId, { onEvent: handleWsEvent });

  const resizeInput = useCallback(() => {
    const textarea = inputRef.current;
    if (!textarea) {
      return;
    }

    textarea.style.height = "0px";
    const nextHeight = Math.min(
      Math.max(textarea.scrollHeight, CHAT_INPUT_MIN_HEIGHT),
      CHAT_INPUT_MAX_HEIGHT,
    );
    textarea.style.height = `${nextHeight}px`;
    textarea.style.overflowY =
      textarea.scrollHeight > CHAT_INPUT_MAX_HEIGHT ? "auto" : "hidden";
  }, []);

  const scrollToBottom = useCallback(() => {
    messagesEndRef.current?.scrollIntoView({ behavior: "smooth" });
  }, []);

  useEffect(() => {
    scrollToBottom();
  }, [messages, scrollToBottom]);

  // Persist messages to sessionStorage
  useEffect(() => {
    saveMessages(projectId, messages);
  }, [projectId, messages]);

  useEffect(() => {
    if (isOpen) {
      const timer = setTimeout(() => inputRef.current?.focus(), 100);
      return () => clearTimeout(timer);
    }
  }, [isOpen]);

  useEffect(() => {
    if (!isOpen) {
      return undefined;
    }

    function handleEscape(event: KeyboardEvent) {
      if (event.key === "Escape") {
        onToggle();
      }
    }

    window.addEventListener("keydown", handleEscape);
    return () => window.removeEventListener("keydown", handleEscape);
  }, [isOpen, onToggle]);

  useEffect(() => {
    if (selectedDeptIds.length > 0) {
      setShowTargets(true);
    }
  }, [selectedDeptIds.length]);

  useEffect(() => {
    resizeInput();
  }, [input, isOpen, resizeInput]);

  const chatMutation = useMutation({
    mutationFn: (message: string) => {
      const deptIds =
        selectedDeptIds.length > 0
          ? selectedDeptIds
          : undefined;
      const orchType = isAutoRoute && orchEnabled ? (orchAgentType ?? undefined) : undefined;
      return sendChatMessage(projectId, message, deptIds, undefined, orchType);
    },
    onSuccess: (data) => {
      const systemMsg: ChatMessage = {
        id: `sys-${Date.now()}`,
        role: "system",
        content: data.summary,
        tasks: data.tasks_created,
        reasoning: data.orchestrator_reasoning ?? undefined,
        timestamp: new Date(),
      };
      setMessages((prev) => [...prev, systemMsg]);
    },
    onError: (error) => {
      const systemMsg: ChatMessage = {
        id: `sys-${Date.now()}`,
        role: "system",
        content:
          error instanceof Error
            ? error.message
            : "Failed to process message.",
        timestamp: new Date(),
      };
      setMessages((prev) => [...prev, systemMsg]);
    },
  });

  function handleSubmit() {
    const trimmed = input.trim();
    if (!trimmed || chatMutation.isPending) return;

    const userMsg: ChatMessage = {
      id: `usr-${Date.now()}`,
      role: "user",
      content: trimmed,
      timestamp: new Date(),
    };
    setMessages((prev) => [...prev, userMsg]);
    setInput("");
    chatMutation.mutate(trimmed);
  }

  function handleKeyDown(e: React.KeyboardEvent<HTMLTextAreaElement>) {
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      handleSubmit();
    }
  }

  // Minimized: show FAB icon
  if (!isOpen) {
    return (
      <button
        className="chat-fab"
        onClick={onToggle}
        title="Open command bar"
        type="button"
      >
        <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
          <path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z" />
        </svg>
      </button>
    );
  }

  const hasMessages = messages.length > 0;

  return (
    <div className="chat-overlay">
      <section
        className={`chat-bar${hasMessages ? " has-messages" : ""}`}
        role="dialog"
        aria-modal="false"
        aria-label="Project command chat"
      >
        <div className="chat-bar-header">
          <span className="chat-overlay-title">Command</span>
          {selectedDeptIds.length > 0 ? (
            <span className="chat-target-badge">
              {String(selectedDeptIds.length)} dept{selectedDeptIds.length !== 1 ? "s" : ""} selected
            </span>
          ) : orchEnabled ? (
            <span className="chat-orch-selector">
              <svg className="chat-orch-icon" width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                <circle cx="12" cy="12" r="3" />
                <path d="M12 1v4M12 19v4M4.22 4.22l2.83 2.83M16.95 16.95l2.83 2.83M1 12h4M19 12h4M4.22 19.78l2.83-2.83M16.95 7.05l2.83-2.83" />
              </svg>
              <select
                className="chat-orch-select"
                value={orchAgentType ?? "claude"}
                onChange={(e) => handleOrchAgentChange(e.target.value as AgentType)}
                disabled={orchUpdateMutation.isPending}
                title="Orchestrator AI model"
              >
                {ORCHESTRATOR_AGENTS.map((agent) => (
                  <option key={agent} value={agent}>
                    {agent}
                  </option>
                ))}
              </select>
            </span>
          ) : (
            <span className="chat-target-hint">Auto-route</span>
          )}
          <div className="chat-bar-spacer" />
          <button
            className="chat-overlay-btn"
            onClick={() => setShowTargets((prev) => !prev)}
            type="button"
            title="Select targets"
            aria-pressed={showTargets}
          >
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
              <circle cx="12" cy="12" r="10" />
              <circle cx="12" cy="12" r="6" />
              <circle cx="12" cy="12" r="2" />
            </svg>
          </button>
          <button
            className="chat-overlay-btn"
            onClick={onToggle}
            type="button"
            title="Minimize"
          >
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
              <line x1="5" y1="12" x2="19" y2="12" />
            </svg>
          </button>
        </div>

        {showTargets ? (
          <div className="chat-targets">
            <div className="chat-targets-header">
              <span>Target departments</span>
              {selectedDeptIds.length > 0 ? (
                <button
                  className="chat-clear-btn"
                  onClick={onClearTargets}
                  type="button"
                >
                  Clear all
                </button>
              ) : null}
            </div>
            <div className="chat-target-chips">
              {departments.map((dept) => (
                <button
                  key={dept.id}
                  type="button"
                  className={`chat-chip${selectedDeptIdSet.has(dept.id) ? " selected" : ""}`}
                  onClick={() => onToggleDept(dept.id)}
                >
                  {dept.name}
                  {dept.agents.length > 0 ? (
                    <span className="chat-chip-count">
                      {String(dept.agents.length)}
                    </span>
                  ) : null}
                </button>
              ))}
            </div>
          </div>
        ) : null}

        {hasMessages ? (
          <div className="chat-stage">
            <div className="chat-messages">
              {messages.map((msg) =>
                msg.role === "progress" ? (
                  <ProgressMessage key={msg.id} msg={msg} />
                ) : (
                  <div key={msg.id} className={`chat-msg chat-msg-${msg.role}`}>
                    <div className="chat-msg-content">{msg.content}</div>
                    {msg.reasoning ? (
                      <div className="chat-msg-reasoning">
                        <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" style={{ flexShrink: 0, marginTop: "2px" }}>
                          <circle cx="12" cy="12" r="3" />
                          <path d="M12 1v4M12 19v4M4.22 4.22l2.83 2.83M16.95 16.95l2.83 2.83M1 12h4M19 12h4M4.22 19.78l2.83-2.83M16.95 7.05l2.83-2.83" />
                        </svg>
                        <span>{msg.reasoning}</span>
                      </div>
                    ) : null}
                    {msg.tasks && msg.tasks.length > 0 ? (
                      <div className="chat-msg-tasks">
                        {msg.tasks.map((t) => (
                          <div key={t.task_id} className="chat-task-chip">
                            <span className="chat-task-dept">{t.department_name}</span>
                            <span className="chat-task-agent">{t.agent_name}</span>
                            <span className="chat-task-title">{t.title}</span>
                          </div>
                        ))}
                      </div>
                    ) : null}
                    {msg.linkTo ? (
                      <div style={{ marginTop: "10px" }}>
                        <Link
                          to={msg.linkTo}
                          className="button secondary small"
                          style={{ textDecoration: "none" }}
                          onClick={onToggle}
                        >
                          Review proposal
                        </Link>
                      </div>
                    ) : null}
                  </div>
                ),
              )}
              <div ref={messagesEndRef} />
            </div>
          </div>
        ) : null}

        <div className="chat-input-row">
          <textarea
            ref={inputRef}
            className="chat-input"
            placeholder={
              selectedDeptIds.length > 0
                ? "Describe the task..."
                : isAutoRoute && orchEnabled
                  ? "Describe the task (AI orchestrator analyzes & routes)..."
                  : "Describe the task (auto-routes to departments)..."
            }
            value={input}
            onChange={(e) => setInput(e.target.value)}
            onKeyDown={handleKeyDown}
            rows={1}
            disabled={chatMutation.isPending}
          />
          <button
            className="chat-send-btn"
            onClick={handleSubmit}
            disabled={!input.trim() || chatMutation.isPending}
            type="button"
          >
            {chatMutation.isPending ? (
              <span className="chat-spinner" />
            ) : (
              <svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
                <line x1="22" y1="2" x2="11" y2="13" />
                <polygon points="22 2 15 22 11 13 2 9 22 2" />
              </svg>
            )}
          </button>
        </div>
      </section>
    </div>
  );
}
