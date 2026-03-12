import { useDraggable, useDroppable } from "@dnd-kit/core";
import { useEffect, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import {
  deleteAgent,
  listAgents,
  updateAgent,
} from "@/features/agent-management/api/agents-api";
import type { Agent, AgentType } from "@/features/agent-management/model/types";
import { queryKeys } from "@/shared/api/query-keys";
import { useTerminalStore } from "@/shared/state/runtime-shell-store";
import { useRuntimeControlStore } from "@/shared/state/runtime-workspace-store";
import { cn } from "@/shared/utils/cn";

type AgentActivityEvent = {
  stage?: string;
  title?: string;
  workId?: string;
};

type AgentCharacterCardProps = {
  agent: Agent;
  latestEvent?: AgentActivityEvent;
  activitySummary?: {
    status?: "busy" | "active" | "warning" | "idle";
    statusLabel: string;
    statusColor: string;
    headline: string;
    detail: string;
    updatedAgo: string;
  };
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

const AGENT_TYPE_OPTIONS: readonly AgentType[] = ["claude", "codex", "gemini"] as const;

const STAGE_STEPS = ["PLAN", "WORK", "REVIEW", "COMPOUND"] as const;

const STAGE_META: Record<string, { label: string; color: string; icon: string; desc: string }> = {
  PLAN:     { label: "기획",    color: "#60a5fa", icon: "🗺️",  desc: "전략 수립 중" },
  WORK:     { label: "실행",    color: "#34d399", icon: "⚡",  desc: "작업 실행 중" },
  REVIEW:   { label: "검토",    color: "#f59e0b", icon: "🔍",  desc: "결과물 검토 중" },
  COMPOUND: { label: "통합",    color: "#a78bfa", icon: "🔗",  desc: "최종 통합 중" },
  CYCLE_END:{ label: "완료",    color: "#4ade80", icon: "✅",  desc: "업무 완료" },
  BLOCKED:  { label: "대기",    color: "#94a3b8", icon: "⏸️", desc: "승인 대기 중" },
};

function AgentStatusPanel({
  latestEvent,
  activitySummary,
  themeColor,
}: {
  latestEvent?: AgentActivityEvent;
  activitySummary?: {
    status?: "busy" | "active" | "warning" | "idle";
    statusLabel: string;
    statusColor: string;
    headline: string;
    detail: string;
    updatedAgo: string;
  };
  themeColor: string;
}) {
  if (!latestEvent) {
    return (
      <div style={{
        flex: 1,
        display: "flex",
        flexDirection: "column",
        alignItems: "center",
        justifyContent: "center",
        gap: "12px",
        color: "#475569",
      }}>
        <div style={{ fontSize: "36px", opacity: 0.2 }}>🏢</div>
        <div style={{ fontSize: "12px", fontWeight: "500", color: "#64748b", textAlign: "center" }}>
          지시 대기 중
        </div>
        <div style={{ fontSize: "11px", color: "#475569", textAlign: "center" }}>
          CEO의 업무 지시를 기다리고 있습니다
        </div>
      </div>
    );
  }

  const stage = latestEvent.stage?.toUpperCase() || "PLAN";
  const meta = STAGE_META[stage] || STAGE_META["PLAN"];
  const currentStepIdx = STAGE_STEPS.indexOf(stage as typeof STAGE_STEPS[number]);

  return (
    <div style={{ flex: 1, minHeight: 0, display: "flex", flexDirection: "column", gap: "12px" }}>
      {/* 업무 ID + 제목 */}
      <div style={{
        padding: "12px 14px",
        borderRadius: "12px",
        background: `${themeColor}0d`,
        border: `1px solid ${themeColor}22`,
      }}>
        <div style={{ fontSize: "9px", fontWeight: "700", color: themeColor, letterSpacing: "0.12em", textTransform: "uppercase", marginBottom: "8px", opacity: 0.8 }}>
          현재 업무
        </div>
        <div style={{
          fontSize: "13px",
          fontWeight: "700",
          color: "#f1f5f9",
          lineHeight: 1.4,
          marginBottom: "6px",
        }}>
          {latestEvent.title || "업무 진행 중"}
        </div>
        <div style={{ fontSize: "10px", color: "#64748b", fontFamily: "monospace" }}>
          {latestEvent.workId ? `#${latestEvent.workId.slice(0, 12)}` : "—"}
        </div>
      </div>

      {/* 단계 진행 표시 */}
      <div style={{
        padding: "12px 14px",
        borderRadius: "12px",
        background: "rgba(15,23,42,0.5)",
        border: "1px solid rgba(255,255,255,0.06)",
      }}>
        <div style={{ fontSize: "9px", fontWeight: "700", color: "#64748b", letterSpacing: "0.12em", textTransform: "uppercase", marginBottom: "10px" }}>
          진행 단계
        </div>
        <div style={{ display: "flex", alignItems: "center", gap: "0px" }}>
          {STAGE_STEPS.map((s, idx) => {
            const isDone = currentStepIdx > idx;
            const isCurrent = currentStepIdx === idx;
            const sm = STAGE_META[s];
            return (
              <div key={s} style={{ display: "flex", alignItems: "center", flex: 1 }}>
                <div style={{ display: "flex", flexDirection: "column", alignItems: "center", gap: "4px", flex: 1 }}>
                  <div style={{
                    width: "28px",
                    height: "28px",
                    borderRadius: "50%",
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "center",
                    fontSize: "13px",
                    background: isDone
                      ? `${sm.color}33`
                      : isCurrent
                        ? `${sm.color}22`
                        : "rgba(255,255,255,0.04)",
                    border: isCurrent
                      ? `2px solid ${sm.color}`
                      : isDone
                        ? `1px solid ${sm.color}55`
                        : "1px solid rgba(255,255,255,0.08)",
                    boxShadow: isCurrent ? `0 0 10px ${sm.color}55` : "none",
                    transition: "all 0.3s ease",
                  }}>
                    {isDone ? "✓" : sm.icon}
                  </div>
                  <span style={{
                    fontSize: "8px",
                    fontWeight: isCurrent ? "800" : "500",
                    color: isCurrent ? sm.color : isDone ? sm.color + "99" : "#475569",
                    textTransform: "uppercase",
                    letterSpacing: "0.06em",
                  }}>
                    {sm.label}
                  </span>
                </div>
                {idx < STAGE_STEPS.length - 1 && (
                  <div style={{
                    height: "1px",
                    width: "100%",
                    background: isDone
                      ? `linear-gradient(90deg, ${STAGE_META[STAGE_STEPS[idx]].color}66, ${STAGE_META[STAGE_STEPS[idx + 1]].color}33)`
                      : "rgba(255,255,255,0.07)",
                    flexShrink: 1,
                    marginBottom: "14px",
                  }} />
                )}
              </div>
            );
          })}
        </div>
      </div>

      {/* 현재 상태 메시지 */}
      <div style={{
        padding: "10px 14px",
        borderRadius: "10px",
        background: `${meta.color}0f`,
        border: `1px solid ${meta.color}25`,
        display: "flex",
        alignItems: "center",
        gap: "10px",
        flex: 1,
      }}>
        <span style={{ fontSize: "20px", flexShrink: 0 }}>{meta.icon}</span>
        <div style={{ minWidth: 0 }}>
          <div style={{ fontSize: "12px", fontWeight: "700", color: meta.color, marginBottom: "2px" }}>
            {meta.desc}
          </div>
          {activitySummary && (
            <div style={{ fontSize: "11px", color: "#94a3b8", lineHeight: 1.4 }}>
              {activitySummary.updatedAgo} 업데이트
            </div>
          )}
        </div>
      </div>
    </div>
  );
}

type ResizeCorner = "nw" | "ne" | "sw" | "se";

const MIN_CARD_WIDTH = 250;
const MIN_CARD_HEIGHT = 150;
const DEFAULT_CARD_SIZE = { width: 453, height: 553 };

export function AgentCharacterCard({
  agent,
  latestEvent,
  activitySummary,
  branchColor,
  isReceivingReport,
}: AgentCharacterCardProps) {
  const queryClient = useQueryClient();
  const { workdir } = useRuntimeControlStore();
  const {
    toggleWindow,
    agentPositions,
    updateAgentPosition,
    agentSizes,
    updateAgentSize,
    zoom,
    agentBusy,
  } = useTerminalStore();

  // 조직 개편용 Drag & Drop 설정
  const { setNodeRef: setDroppableRef, isOver } = useDroppable({
    id: agent.id,
    data: { type: "agent-card", agent },
  });

  const { attributes, listeners, setNodeRef: setDraggableRef, isDragging: isOrgDragging } = useDraggable({
    id: `org-${agent.id}`,
    data: { type: "org-reorder", agentId: agent.id },
  });

  const [isSettingsOpen, setSettingsOpen] = useState(false);
  const [settingsAgentType, setSettingsAgentType] = useState<AgentType>(agent.type);
  const [settingsRoleName, setSettingsRoleName] = useState(agent.roleName);
  const [settingsSupervisorId, setSettingsSupervisorId] = useState(
    agent.reportsTo ?? "none",
  );
  const [settingsModelOverride, setSettingsModelOverride] = useState(
    agent.modelOverride ?? "",
  );
  const [isDragging, setIsDragging] = useState(false);
  const [isResizing, setIsResizing] = useState(false);

  const theme = AGENT_THEMES[agent.type];
  const status = activitySummary?.status;
  const hasActivityStatus = typeof status === "string";
  const isWorkingStatus = status === "busy" || status === "active";
  // 카드 글로우 애니메이션은 실제 작업 중일 때만 활성화한다.
  const isActive = hasActivityStatus ? isWorkingStatus : !!latestEvent;
  const latestEventForPanel =
    hasActivityStatus && status === "idle" ? undefined : latestEvent;
  const position = agentPositions[agent.id] || { x: 0, y: 0 };
  const size = agentSizes[agent.id] || DEFAULT_CARD_SIZE;
  const isCommandRunning = Boolean(agentBusy[agent.id]);

  const allAgentsQuery = useQuery({
    queryKey: queryKeys.agents.list(workdir.trim() || "none"),
    queryFn: () => listAgents(workdir),
    enabled: !!workdir.trim() && isSettingsOpen,
  });

  useEffect(() => {
    setSettingsAgentType(agent.type);
  }, [agent.type]);

  useEffect(() => {
    setSettingsRoleName(agent.roleName);
  }, [agent.roleName]);

  useEffect(() => {
    setSettingsSupervisorId(agent.reportsTo ?? "none");
  }, [agent.reportsTo]);

  useEffect(() => {
    setSettingsModelOverride(agent.modelOverride ?? "");
  }, [agent.modelOverride]);

  const handleMouseDown = (e: React.MouseEvent) => {
    if (isSettingsOpen) return;
    if ((e.target as HTMLElement).closest(".icon-button")) return;
    if ((e.target as HTMLElement).closest(".resize-handle")) return;
    if ((e.target as HTMLElement).closest(".agent-window")) return;
    if ((e.target as HTMLElement).closest(".character-avatar")) return; // 아바타(핸들) 클릭 시에는 카드 이동 무시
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
      void queryClient.invalidateQueries({
        queryKey: queryKeys.runtime.orgChart(workdir.trim() || "none"),
      });
      void queryClient.invalidateQueries({
        queryKey: ["runtime", "scaling-status", workdir.trim() || "none"],
      });
    },
  });

  const updateMutation = useMutation({
    mutationFn: (updates: Partial<Agent>) => updateAgent(workdir, agent.id, updates),
    onSuccess: () => {
      void queryClient.invalidateQueries({
        queryKey: queryKeys.agents.list(workdir.trim() || "none"),
      });
      void queryClient.invalidateQueries({
        queryKey: queryKeys.runtime.orgChart(workdir.trim() || "none"),
      });
      void queryClient.invalidateQueries({
        queryKey: ["runtime", "scaling-status", workdir.trim() || "none"],
      });
      setSettingsOpen(false);
    },
  });

  const handleSaveSettings = () => {
    if (!workdir.trim()) {
      setSettingsOpen(false);
      return;
    }

    const nextRoleName = settingsRoleName.trim();
    if (!nextRoleName) {
      return;
    }

    const nextAgentType = settingsAgentType;
    const nextSupervisorId =
      settingsSupervisorId === "none" ? null : settingsSupervisorId;
    const nextModelOverride = settingsModelOverride.trim();
    const currentModelOverride = agent.modelOverride ?? "";

    if (
      nextAgentType === agent.type &&
      nextRoleName === agent.roleName &&
      nextSupervisorId === (agent.reportsTo ?? null) &&
      nextModelOverride === currentModelOverride
    ) {
      setSettingsOpen(false);
      return;
    }

    updateMutation.mutate({
      type: nextAgentType,
      roleName: nextRoleName,
      reportsTo: nextSupervisorId,
      modelOverride: nextModelOverride,
    });
  };

  const handleCloseSettings = () => {
    setSettingsAgentType(agent.type);
    setSettingsRoleName(agent.roleName);
    setSettingsSupervisorId(agent.reportsTo ?? "none");
    setSettingsModelOverride(agent.modelOverride ?? "");
    setSettingsOpen(false);
  };

  return (
    <article
      ref={setDroppableRef}
      className={cn(
        "agent-character-card",
        isActive && "is-active",
        isCommandRunning && "is-command-running",
        isDragging && "dragging",
        isReceivingReport && "receiving-report",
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
        border: isOver 
          ? `2px solid ${theme.color}` 
          : `1px solid ${isActive ? theme.color : "rgba(255, 255, 255, 0.05)"}`,
        boxShadow: isOver
          ? `0 0 60px ${theme.color}aa, 0 0 20px ${theme.color}`
          : isActive 
            ? `0 0 30px ${theme.color}33, 0 10px 40px rgba(0, 0, 0, 0.4)`
            : "0 10px 40px rgba(0, 0, 0, 0.3)",
        padding: "20px",
        gap: "16px",
        scale: isOver ? "1.02" : "1",
      } as any}
    >
      {/* 드롭 안내 오버레이 */}
      {isOver && (
        <div style={{
          position: "absolute",
          inset: 0,
          backgroundColor: `${theme.color}22`,
          zIndex: 50,
          display: "flex",
          alignItems: "center",
          justifyContent: "center",
          borderRadius: "20px",
          backdropFilter: "blur(4px)",
          border: `2px solid ${theme.color}`,
          pointerEvents: "none"
        }}>
          <span style={{ color: theme.color, fontWeight: "800", fontSize: "14px", textShadow: "0 0 10px rgba(0,0,0,0.5)" }}>
            MAKE {agent.displayName.toUpperCase()} SUPERVISOR
          </span>
        </div>
      )}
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
          <div 
            ref={setDraggableRef}
            {...listeners}
            {...attributes}
            onPointerDown={(e) => {
              e.stopPropagation(); // 부모 카드 이동 및 캔버스 드래그 차단
              // listeners?.onPointerDown(e); // dnd-kit이 이미 연결되어 있으므로 수동 호출 불필요
            }}
            className="character-avatar" 
            style={{ 
              backgroundColor: "rgba(30, 41, 59, 0.8)", // 안전한 다크 배경
              width: "56px", 
              height: "56px", 
              borderRadius: "14px", 
              border: `2px solid ${isActive ? theme.color : "rgba(255, 255, 255, 0.1)"}`,
              cursor: "grab",
              touchAction: "none",
              position: "relative",
              display: "flex",
              alignItems: "center",
              justifyContent: "center",
              zIndex: 10,
              boxShadow: isActive ? `0 0 15px ${theme.color}44` : "none"
            }}
            title="드래그하여 상급자에게 배정"
          >
            {/* 드래그 핸들 도트 아이콘 */}
            <div style={{ 
              position: "absolute", 
              top: "-10px", 
              left: "50%", 
              transform: "translateX(-50%)",
              fontSize: "12px",
              color: theme.color,
              filter: `drop-shadow(0 0 5px ${theme.color})`,
              opacity: 0.9,
              pointerEvents: "none"
            }}>⠿</div>
            
            <span className="character-icon" style={{ fontSize: "32px", pointerEvents: "none", display: "block", lineHeight: 1 }}>{theme.icon}</span>
            <div
              className={cn("status-indicator", isActive ? "online" : "offline")}
              title={isActive ? "Working" : "Idle"}
              style={{
                position: "absolute",
                bottom: "-4px",
                right: "-4px",
                width: "16px",
                height: "16px",
                border: "2px solid var(--ac-ref-color-navy950, #020617)",
                backgroundColor: isActive ? theme.color : "#475569",
                boxShadow: isActive ? `0 0 10px ${theme.color}` : "none",
                borderRadius: "50%",
                zIndex: 20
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
            <p
              className="character-role"
              style={{
                fontSize: "14px",
                color: "var(--ac-ref-color-slate200, #e2e8f0)",
                margin: "4px 0 0",
                fontWeight: "500",
              }}
            >
              {agent.roleName}
            </p>

            <div
              style={{
                marginTop: "8px",
                display: "flex",
                alignItems: "center",
                gap: "6px",
                flexWrap: "wrap",
              }}
            >
              <span
                style={{
                  fontSize: "10px",
                  padding: "2px 8px",
                  borderRadius: "999px",
                  background: "rgba(255,255,255,0.08)",
                  color: "var(--ac-ref-color-slate300, #cbd5e1)",
                  border: "1px solid rgba(255,255,255,0.08)",
                }}
              >
                Model {agent.modelOverride || "auto"}
              </span>
              <span
                style={{
                  fontSize: "10px",
                  padding: "2px 8px",
                  borderRadius: "999px",
                  background: "rgba(255,255,255,0.08)",
                  color: "var(--ac-ref-color-slate400, #94a3b8)",
                  border: "1px solid rgba(255,255,255,0.08)",
                }}
              >
                Reports {agent.reportsTo ? "linked" : "CEO"}
              </span>
            </div>

            {activitySummary ? (
              <div
                style={{
                  marginTop: "8px",
                  padding: "8px",
                  borderRadius: "10px",
                  border: `1px solid ${activitySummary.statusColor}33`,
                  background: `${activitySummary.statusColor}12`,
                  display: "grid",
                  gap: "4px",
                }}
              >
                <div
                  style={{
                    display: "flex",
                    justifyContent: "space-between",
                    alignItems: "center",
                    gap: "8px",
                  }}
                >
                  <span
                    style={{
                      fontSize: "10px",
                      fontWeight: "700",
                      color: activitySummary.statusColor,
                      textTransform: "uppercase",
                      letterSpacing: "0.08em",
                    }}
                  >
                    {activitySummary.statusLabel}
                  </span>
                  <span
                    style={{
                      fontSize: "10px",
                      color: "var(--ac-ref-color-slate400, #94a3b8)",
                    }}
                  >
                    {activitySummary.updatedAgo}
                  </span>
                </div>
                <p
                  style={{
                    margin: 0,
                    fontSize: "11px",
                    color: "var(--ac-ref-color-slate100, #f1f5f9)",
                    lineHeight: 1.35,
                  }}
                >
                  {activitySummary.headline}
                </p>
                <p
                  style={{
                    margin: 0,
                    fontSize: "10px",
                    color: "var(--ac-ref-color-slate400, #94a3b8)",
                    lineHeight: 1.35,
                  }}
                >
                  {activitySummary.detail}
                </p>
              </div>
            ) : null}
          </div>
        </div>

        <div className="character-actions" style={{ flexDirection: "row", gap: "4px" }}>
          <button
            className="icon-button"
            title="상세 설정"
            onClick={() => setSettingsOpen((prev) => !prev)}
            style={{ width: "28px", height: "28px", borderRadius: "8px" }}
          >
            <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
              <circle cx="12" cy="12" r="3" />
              <path d="M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09a1.65 1.65 0 0 0-1-1.51 1.65 1.65 0 0 0-1.82.33l-.06.06A2 2 0 1 1 4.37 17l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09a1.65 1.65 0 0 0 1.51-1 1.65 1.65 0 0 0-.33-1.82L4.21 7.3A2 2 0 1 1 7.04 4.47l.06.06a1.65 1.65 0 0 0 1.82.33h.01a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51h.01a1.65 1.65 0 0 0 1.82-.33l.06-.06A2 2 0 1 1 19.53 7.3l-.06.06a1.65 1.65 0 0 0-.33 1.82v.01a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z" />
            </svg>
          </button>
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

      {isSettingsOpen ? (
        <section
          style={{
            padding: "14px",
            borderRadius: "14px",
            border: `1px solid ${theme.color}33`,
            background: "rgba(15, 23, 42, 0.62)",
            display: "grid",
            gap: "12px",
          }}
        >
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
            <strong style={{ fontSize: "12px", color: theme.color, letterSpacing: "0.06em", textTransform: "uppercase" }}>
              Detailed Settings
            </strong>
            <button
              className="button secondary small"
              type="button"
              onClick={handleCloseSettings}
            >
              Close
            </button>
          </div>

          <label style={{ display: "grid", gap: "6px" }}>
            <span style={{ fontSize: "11px", color: "var(--ac-ref-color-slate400, #94a3b8)" }}>
              Provider
            </span>
            <select
              value={settingsAgentType}
              onChange={(event) =>
                setSettingsAgentType(event.target.value as AgentType)
              }
            >
              {AGENT_TYPE_OPTIONS.map((type) => (
                <option key={type} value={type}>
                  {type}
                </option>
              ))}
            </select>
          </label>

          <label style={{ display: "grid", gap: "6px" }}>
            <span style={{ fontSize: "11px", color: "var(--ac-ref-color-slate400, #94a3b8)" }}>
              Role name
            </span>
            <input
              value={settingsRoleName}
              onChange={(event) => setSettingsRoleName(event.target.value)}
              placeholder="role name"
            />
          </label>

          <label style={{ display: "grid", gap: "6px" }}>
            <span style={{ fontSize: "11px", color: "var(--ac-ref-color-slate400, #94a3b8)" }}>
              Reports to
            </span>
            <select
              value={settingsSupervisorId}
              onChange={(event) => setSettingsSupervisorId(event.target.value)}
            >
              <option value="none">CEO</option>
              {allAgentsQuery.data
                ?.filter((candidate) => candidate.id !== agent.id)
                .map((candidate) => (
                  <option key={candidate.id} value={candidate.id}>
                    {candidate.displayName} ({candidate.roleName})
                  </option>
                ))}
            </select>
          </label>

          <label style={{ display: "grid", gap: "6px" }}>
            <span style={{ fontSize: "11px", color: "var(--ac-ref-color-slate400, #94a3b8)" }}>
              Model override
            </span>
            <input
              value={settingsModelOverride}
              onChange={(event) => setSettingsModelOverride(event.target.value)}
              placeholder="auto"
            />
          </label>

          {allAgentsQuery.isError ? (
            <p style={{ margin: 0, color: "var(--md-sys-color-error, red)", fontSize: "12px" }}>
              Failed to load agent options.
            </p>
          ) : null}

          <div style={{ display: "flex", justifyContent: "flex-end", gap: "8px" }}>
            <button
              className="button secondary small"
              type="button"
              onClick={handleCloseSettings}
            >
              Cancel
            </button>
            <button
              className="button small"
              type="button"
              onClick={handleSaveSettings}
              disabled={updateMutation.isPending || !settingsRoleName.trim()}
            >
              {updateMutation.isPending ? "Saving..." : "Save"}
            </button>
          </div>
        </section>
      ) : null}

      {/* 업무 현황 */}
      <AgentStatusPanel
        latestEvent={latestEventForPanel}
        activitySummary={activitySummary}
        themeColor={theme.color}
      />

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
