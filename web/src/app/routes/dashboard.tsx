import { useEffect, useMemo, useRef, useState } from "react";
import { useLoaderData } from "react-router-dom";
import { useQuery, useQueryClient } from "@tanstack/react-query";

import {
  getAgentLayout,
  listAgents,
  saveAgentLayout,
} from "@/features/agent-management/api/agents-api";
import { AgentCharacterCard } from "@/features/agent-management/ui/agent-character-card";
import { AgentConnectionMap } from "@/features/agent-management/ui/agent-connection-map";
import { AgentCreateForm } from "@/features/agent-management/ui/agent-create-form";
import { AgentWindow } from "@/features/agent-management/ui/agent-window";
import {
  type ElementSize,
  type WindowPosition,
  useTerminalStore,
} from "@/features/agent-management/store/terminal-store";
import { listCommunicationLogs } from "@/features/communication-log/api/logs-api";
import { listGoalCards } from "@/features/goal-board/api/goals-api";
import {
  getRuntimeAgentGuidelines,
  getRuntimeWebSocketUrl,
} from "@/features/runtime-control/api/runtime-api";
import type {
  RuntimeEvent,
  RuntimeSocketMessage,
} from "@/features/runtime-control/model/runtime-types";
import { useRuntimeControlStore } from "@/features/runtime-control/store/runtime-control-store";
import { queryKeys } from "@/shared/api/query-keys";
import { usePageTitle } from "@/shared/ui/hooks/use-page-title";

import { OrganizationPage } from "@/features/organization/routes/organization-page";

const MIN_ZOOM = 0.1;
const MAX_ZOOM = 3;
const DEFAULT_AGENT_SIZE: ElementSize = { width: 453, height: 553 };
const CENTER_STACK_OFFSET = 24;

function clampZoom(value: number) {
  return Math.max(MIN_ZOOM, Math.min(MAX_ZOOM, value));
}

function isRuntimeSocketMessage(value: unknown): value is RuntimeSocketMessage {
  if (!value || typeof value !== "object") {
    return false;
  }

  return "type" in value && typeof value.type === "string";
}

function toAgentActivityEvent(message: Extract<RuntimeSocketMessage, { type: "runtime:agent_stream" }>): RuntimeEvent {
  const stream = message.payload.stream;
  const level =
    stream === "stderr"
      ? "warning"
      : stream === "system"
        ? "info"
        : "info";

  return {
    timestamp: message.payload.timestamp,
    level,
    stage: stream.toUpperCase(),
    agent: message.payload.agent,
    workdir: message.payload.workdir,
    workId: message.payload.requestId,
    operatingMode: "governed",
    riskLevel: stream === "stderr" ? "high" : "unknown",
    policyHash: "unknown",
    message: message.payload.content,
    source: "runtime:agent_stream",
  };
}

export async function dashboardLoader() {
  const [agents, logs, goals] = await Promise.all([
    listAgents(),
    listCommunicationLogs(),
    listGoalCards(),
  ]);

  return {
    agentCount: agents.length,
    logCount: logs.length,
    goalCount: goals.length,
    blockedGoalCount: goals.filter((goal) => goal.status === "blocked").length,
  };
}

export function DashboardPage() {
  const queryClient = useQueryClient();
  usePageTitle("Spatial Agent Canvas");
  const summary = useLoaderData() as Awaited<ReturnType<typeof dashboardLoader>>;
  const [isAddPanelOpen, setAddPanelOpen] = useState(false);
  const [isOrgPanelOpen, setOrgPanelOpen] = useState(false);
  const [loadedLayoutWorkdir, setLoadedLayoutWorkdir] = useState("");
  const { workdir } = useRuntimeControlStore();
  const normalizedWorkdir = workdir.trim();
  const [agentActivityMap, setAgentActivityMap] = useState<Record<string, RuntimeEvent>>({});
  const [reportingPulses, setReportingPulses] = useState<Array<{ from: string; to: string; id: string }>>([]);
  const [receivingState, setReceivingState] = useState<Record<string, boolean>>({});
  const previousActivityRef = useRef<Record<string, boolean>>({});
  const storedPositionIdsRef = useRef<Set<string>>(new Set());
  const layoutFetchSeqRef = useRef(0);

  const toggleAddPanel = () => {
    const nextOpen = !isAddPanelOpen;
    if (nextOpen && normalizedWorkdir) {
      void queryClient.fetchQuery({
        queryKey: queryKeys.runtime.agentGuidelines(normalizedWorkdir),
        queryFn: () => getRuntimeAgentGuidelines(normalizedWorkdir),
        staleTime: 0,
      }).catch(() => undefined);
    }
    setAddPanelOpen(nextOpen);
  };

  // Spatial State
  const {
    zoom,
    setZoom,
    pan,
    setPan,
    openWindows,
    agentPositions,
    agentSizes,
    updateAgentPosition,
    updateAgentSize,
    registerAgentAliases,
  } = useTerminalStore();
  const canvasRef = useRef<HTMLDivElement>(null);

  const agentsQuery = useQuery({
    queryKey: queryKeys.agents.list(normalizedWorkdir || "none"),
    queryFn: () => listAgents(normalizedWorkdir),
    enabled: !!normalizedWorkdir,
  });

  useEffect(() => {
    agentsQuery.data?.forEach((agent) => {
      registerAgentAliases(agent.id, [
        agent.id,
        agent.roleName,
        agent.displayName,
        agent.type,
      ]);
    });
  }, [agentsQuery.data, registerAgentAliases]);

  useEffect(() => {
    if (!normalizedWorkdir) {
      setLoadedLayoutWorkdir("");
      storedPositionIdsRef.current = new Set();
      return;
    }

    const requestSeq = layoutFetchSeqRef.current + 1;
    layoutFetchSeqRef.current = requestSeq;
    setLoadedLayoutWorkdir("");

    void getAgentLayout(normalizedWorkdir)
      .then((layout) => {
        if (layoutFetchSeqRef.current !== requestSeq) {
          return;
        }

        storedPositionIdsRef.current = new Set(Object.keys(layout.positions));
        Object.entries(layout.positions).forEach(([agentId, position]) => {
          updateAgentPosition(agentId, position);
        });
        Object.entries(layout.sizes).forEach(([agentId, size]) => {
          updateAgentSize(agentId, size);
        });
      })
      .catch(() => {
        if (layoutFetchSeqRef.current !== requestSeq) {
          return;
        }

        storedPositionIdsRef.current = new Set();
      })
      .finally(() => {
        if (layoutFetchSeqRef.current !== requestSeq) {
          return;
        }

        setLoadedLayoutWorkdir(normalizedWorkdir);
      });
  }, [normalizedWorkdir, updateAgentPosition, updateAgentSize]);

  useEffect(() => {
    if (!normalizedWorkdir || loadedLayoutWorkdir !== normalizedWorkdir) {
      return;
    }

    const agents = agentsQuery.data ?? [];
    if (agents.length === 0) {
      return;
    }

    const rect = canvasRef.current?.getBoundingClientRect();
    const viewportCenterX = rect ? rect.width / 2 : window.innerWidth / 2;
    const viewportCenterY = rect ? rect.height / 2 : window.innerHeight / 2;
    const worldCenterX = (viewportCenterX - pan.x) / zoom;
    const worldCenterY = (viewportCenterY - pan.y) / zoom;

    let missingIndex = 0;
    agents.forEach((agent) => {
      if (storedPositionIdsRef.current.has(agent.id)) {
        return;
      }

      if (agentPositions[agent.id]) {
        return;
      }

      const size = agentSizes[agent.id] ?? DEFAULT_AGENT_SIZE;
      const offset = missingIndex * CENTER_STACK_OFFSET;
      updateAgentPosition(agent.id, {
        x: worldCenterX - size.width / 2 + offset,
        y: worldCenterY - size.height / 2 + offset,
      });
      missingIndex += 1;
    });
  }, [
    agentPositions,
    agentSizes,
    agentsQuery.data,
    loadedLayoutWorkdir,
    normalizedWorkdir,
    pan.x,
    pan.y,
    zoom,
    updateAgentPosition,
  ]);

  useEffect(() => {
    if (!normalizedWorkdir || loadedLayoutWorkdir !== normalizedWorkdir) {
      return;
    }

    const agents = agentsQuery.data ?? [];
    const positions: Record<string, WindowPosition> = {};
    const sizes: Record<string, ElementSize> = {};

    agents.forEach((agent) => {
      if (agentPositions[agent.id]) {
        positions[agent.id] = agentPositions[agent.id];
      }

      if (agentSizes[agent.id]) {
        sizes[agent.id] = agentSizes[agent.id];
      }
    });

    const payload = { positions, sizes };
    const timeout = window.setTimeout(() => {
      void saveAgentLayout(normalizedWorkdir, payload).catch(() => {
        // no-op
      });
    }, 150);

    return () => window.clearTimeout(timeout);
  }, [
    normalizedWorkdir,
    loadedLayoutWorkdir,
    agentsQuery.data,
    agentPositions,
    agentSizes,
  ]);

  useEffect(() => {
    const prevBodyOverflow = document.body.style.overflow;
    const prevHtmlOverflow = document.documentElement.style.overflow;
    const prevBodyOverscroll = document.body.style.overscrollBehavior;

    document.body.style.overflow = "hidden";
    document.documentElement.style.overflow = "hidden";
    document.body.style.overscrollBehavior = "none";

    return () => {
      document.body.style.overflow = prevBodyOverflow;
      document.documentElement.style.overflow = prevHtmlOverflow;
      document.body.style.overscrollBehavior = prevBodyOverscroll;
    };
  }, []);

  // Handle Canvas Pan & Zoom
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;

    const handleWheelManual = (e: WheelEvent) => {
      // 오버레이나 팝업 내부에서의 스크롤은 캔버스 이동을 무시
      const target = e.target as HTMLElement;
      if (target.closest(".section-card") || target.closest(".add-agent-popover")) {
        return;
      }

      if (e.ctrlKey || e.metaKey) {
        e.preventDefault();
        const rect = canvas.getBoundingClientRect();
        const pointerX = e.clientX - rect.left;
        const pointerY = e.clientY - rect.top;

        const previousZoom = zoom;
        const zoomSpeed = 0.005;
        const delta = -e.deltaY * zoomSpeed;
        const nextZoom = clampZoom(previousZoom + delta);
        if (nextZoom === previousZoom) {
          return;
        }

        const worldX = (pointerX - pan.x) / previousZoom;
        const worldY = (pointerY - pan.y) / previousZoom;
        const nextPan = {
          x: pointerX - worldX * nextZoom,
          y: pointerY - worldY * nextZoom,
        };

        setZoom(nextZoom);
        setPan(nextPan);
      } else {
        setPan({ x: pan.x - e.deltaX, y: pan.y - e.deltaY });
      }
    };

    canvas.addEventListener("wheel", handleWheelManual, { passive: false });
    return () => canvas.removeEventListener("wheel", handleWheelManual);
  }, [zoom, pan, setZoom, setPan]);

  useEffect(() => {
    if (!normalizedWorkdir) {
      setAgentActivityMap({});
      return;
    }

    const socket = new WebSocket(getRuntimeWebSocketUrl());

    socket.onopen = () => {
      socket.send(
        JSON.stringify({
          type: "runtime:subscribe",
          workdir: normalizedWorkdir,
        }),
      );
    };

    socket.onmessage = (event) => {
      try {
        const parsed = JSON.parse(String(event.data)) as unknown;
        if (!isRuntimeSocketMessage(parsed)) {
          return;
        }

        if (parsed.type === "runtime:snapshot" && parsed.payload.workdir) {
          queryClient.setQueryData(
            queryKeys.runtime.status(parsed.payload.workdir),
            parsed.payload,
          );
          return;
        }

        if (parsed.type === "runtime:agent_stream") {
          // Server-side websocket subscription already filters by workdir.
          setAgentActivityMap((previous) => ({
            ...previous,
            [parsed.payload.agent]: toAgentActivityEvent(parsed),
          }));
        }
      } catch {
        // no-op
      }
    };

    return () => {
      socket.close();
    };
  }, [normalizedWorkdir, queryClient]);

  const handleMouseDown = (e: React.MouseEvent) => {
    if (e.target !== canvasRef.current) return;
    const startX = e.clientX - pan.x;
    const startY = e.clientY - pan.y;

    const handleMouseMove = (moveEvent: MouseEvent) => {
      setPan({ x: moveEvent.clientX - startX, y: moveEvent.clientY - startY });
    };

    const handleMouseUp = () => {
      document.removeEventListener("mousemove", handleMouseMove);
      document.removeEventListener("mouseup", handleMouseUp);
    };

    document.addEventListener("mousemove", handleMouseMove);
    document.addEventListener("mouseup", handleMouseUp);
  };

  const agentEventsMap = useMemo(() => agentActivityMap, [agentActivityMap]);

  // 보고 애니메이션 트리거 (활동 종료 감지)
  useEffect(() => {
    const agents = agentsQuery.data ?? [];
    const currentActivity: Record<string, boolean> = {};
    
    agents.forEach(agent => {
      currentActivity[agent.id] = !!agentEventsMap[agent.id] || !!agentEventsMap[agent.roleName];
    });

    // 상태가 Active(true) -> Inactive(false)로 바뀐 에이전트 찾기
    agents.forEach(agent => {
      const wasActive = previousActivityRef.current[agent.id];
      const isActive = currentActivity[agent.id];

      if (wasActive && !isActive && agent.reportsTo) {
        const pulseId = `${agent.id}-report-${Date.now()}`;
        const targetId = agent.reportsTo!;
        setReportingPulses(prev => [...prev, { from: agent.id, to: targetId, id: pulseId }]);
        
        // 1.5초 후(패킷 도착 시점) 수신 효과(Ripple/Shake) 트리거
        setTimeout(() => {
          setReceivingState(prev => ({ ...prev, [targetId]: true }));
          
          // 0.4초 후 수신 효과 종료
          setTimeout(() => {
            setReceivingState(prev => ({ ...prev, [targetId]: false }));
          }, 400);
        }, 1500);

        // 1.5초 후 애니메이션 제거
        setTimeout(() => {
          setReportingPulses(prev => prev.filter(p => p.id !== pulseId));
        }, 1500);
      }
    });

    previousActivityRef.current = currentActivity;
  }, [agentEventsMap, agentsQuery.data]);

  // 브랜치 컬러 매핑 계산 (Chief 기준 부서별 색상)
  const branchColorMap = useMemo(() => {
    const agents = agentsQuery.data ?? [];
    const chiefs = agents.filter(a => a.orgLevel === "chief");
    const colorMap: Record<string, string> = {};
    const BRANCH_COLORS = ["#818cf8", "#34d399", "#fbbf24", "#f87171", "#60a5fa", "#a78bfa"];
    
    chiefs.forEach((chief, index) => {
      const color = BRANCH_COLORS[index % BRANCH_COLORS.length];
      colorMap[chief.id] = color;
      
      const assignColorToDescendants = (parentId: string) => {
        const children = agents.filter(a => a.reportsTo === parentId);
        children.forEach(child => {
          colorMap[child.id] = color;
          assignColorToDescendants(child.id);
        });
      };
      assignColorToDescendants(chief.id);
    });
    return colorMap;
  }, [agentsQuery.data]);

  return (
    <div style={{ position: "relative", width: "100%", height: "100vh", overflow: "hidden" }}>
      {/* Executive Summary Bar (상단 고정) */}
      <div
        style={{
          position: "fixed",
          top: "20px",
          left: "50%",
          transform: "translateX(-50%)", // 가로 중앙 정렬
          zIndex: 250,
          display: "flex",
          gap: "16px",
          padding: "12px 24px",
          background: "rgba(15, 23, 42, 0.85)",
          backdropFilter: "blur(20px)",
          borderRadius: "16px",
          border: "1px solid rgba(255, 255, 255, 0.08)",
          boxShadow: "0 10px 40px rgba(0, 0, 0, 0.3)",
        }}
      >
        <div style={{ display: "flex", flexDirection: "column" }}>
          <span style={{ fontSize: "10px", color: "var(--ac-ref-color-slate400)", textTransform: "uppercase", letterSpacing: "1px" }}>Active Agents</span>
          <span style={{ fontSize: "20px", fontWeight: "800", color: "var(--ac-ref-color-slate100)" }}>{summary.agentCount}</span>
        </div>
        <div style={{ width: "1px", background: "rgba(255, 255, 255, 0.1)", margin: "4px 0" }} />
        <div style={{ display: "flex", flexDirection: "column" }}>
          <span style={{ fontSize: "10px", color: "var(--ac-ref-color-slate400)", textTransform: "uppercase", letterSpacing: "1px" }}>Total Tasks</span>
          <span style={{ fontSize: "20px", fontWeight: "800", color: "var(--ac-ref-color-slate100)" }}>{summary.goalCount}</span>
        </div>
        <div style={{ width: "1px", background: "rgba(255, 255, 255, 0.1)", margin: "4px 0" }} />
        <div style={{ display: "flex", flexDirection: "column" }}>
          <span style={{ fontSize: "10px", color: "var(--ac-ref-color-slate400)", textTransform: "uppercase", letterSpacing: "1px" }}>Issues</span>
          <span style={{ fontSize: "20px", fontWeight: "800", color: "var(--ac-ref-color-red500)" }}>{summary.blockedGoalCount}</span>
        </div>
      </div>

      <div 
        className="canvas-container" 
        ref={canvasRef}
        onMouseDown={handleMouseDown}
        style={{ width: "100%", height: "100%", position: "absolute", top: 0, left: 0 }}
      >
        <div 
          className="canvas-content"
          style={{ 
            transform: `translate(${pan.x}px, ${pan.y}px) scale(${zoom})`,
          }}
        >
          {/* 에이전트 간 지휘 계통 연결선 */}
          <AgentConnectionMap 
            agents={agentsQuery.data ?? []} 
            positions={agentPositions} 
            sizes={agentSizes} 
            reportingPulses={reportingPulses}
          />

          {/* 에이전트 캐릭터 목록 (자유 드래그 가능) */}
          <div style={{ pointerEvents: "auto", position: "relative", padding: "40px" }}>
            {agentsQuery.data?.map((agent) => (
              <AgentCharacterCard 
                key={agent.id} 
                agent={agent} 
                latestEvent={agentEventsMap[agent.id] ?? agentEventsMap[agent.roleName]}
                branchColor={branchColorMap[agent.id]}
                isReceivingReport={receivingState[agent.id]}
              />
            ))}
          </div>

          {/* 열려있는 터미널 윈도우들 */}
          {agentsQuery.data?.map((agent) => (
            <AgentWindow 
              key={`window-${agent.id}`} 
              agent={agent} 
              logs={openWindows[agent.id]?.logs ?? []}
            />
          ))}

        </div>

        {/* Action Button Group (우상단 고정) */}
        <div
          style={{
            position: "fixed",
            top: "20px",
            right: "20px",
            zIndex: 220,
            display: "flex",
            gap: "12px",
            alignItems: "flex-start",
          }}
        >
          <button
            className="button"
            style={{ fontWeight: "700", padding: "12px 20px" }}
            onClick={() => setOrgPanelOpen(!isOrgPanelOpen)}
          >
            📊 조직도
          </button>
          
          <button
            className="button"
            style={{ fontWeight: "700", padding: "12px 20px" }}
            onClick={toggleAddPanel}
          >
            ＋ 추가
          </button>

          {/* 에이전트 추가 팝업 */}
          {isAddPanelOpen && (
            <section 
              className="section-card add-agent-popover" 
              style={{ 
                position: "absolute",
                top: "60px",
                right: "0",
                width: "400px", 
                maxWidth: "calc(100vw - 48px)",
                animation: "fadeIn 0.2s ease-out"
              }}
            >
              <div className="add-agent-popover-header">
                <h3>새 에이전트 생성</h3>
                <button
                  type="button"
                  className="add-agent-popover-close"
                  onClick={() => setAddPanelOpen(false)}
                >
                  ×
                </button>
              </div>
              <AgentCreateForm onSuccess={() => setAddPanelOpen(false)} />
            </section>
          )}

          {/* 조직도 오버레이 */}
          {isOrgPanelOpen && (
            <section 
              className="section-card" 
              style={{ 
                position: "absolute",
                top: "60px",
                right: "0",
                width: "min(1200px, 95vw)",
                maxHeight: "calc(100vh - 100px)",
                overflowY: "auto",
                overscrollBehavior: "contain", // 스크롤 전파 방지
                zIndex: 300,
                padding: 0,
                animation: "fadeIn 0.2s ease-out",
                boxShadow: "0 20px 60px rgba(0, 0, 0, 0.6)",
                border: "1px solid rgba(255, 255, 255, 0.1)",
              }}
            >
              <div 
                style={{ 
                  position: "sticky", 
                  top: 0, 
                  right: 0, 
                  zIndex: 310, 
                  display: "flex", 
                  justifyContent: "flex-end",
                  padding: "16px 20px 0 0"
                }}
              >
                <button
                  type="button"
                  className="add-agent-popover-close"
                  onClick={() => setOrgPanelOpen(false)}
                >
                  ×
                </button>
              </div>
              <div style={{ marginTop: "-40px" }}>
                <OrganizationPage />
              </div>
            </section>
          )}
        </div>

        {/* 캔버스 컨트롤 UI (화면 고정) */}
        <div className="canvas-controls">
          <div className="zoom-indicator">{Math.round(zoom * 100)}%</div>
          <button className="button secondary" style={{ padding: "4px 8px" }} onClick={() => setZoom(zoom + 0.1)}>+</button>
          <button className="button secondary" style={{ padding: "4px 8px" }} onClick={() => setZoom(zoom - 0.1)}>-</button>
          <button className="button secondary" style={{ padding: "4px 8px" }} onClick={() => { setZoom(1); setPan({ x: 0, y: 0 }); }}>초기화</button>
        </div>
      </div>
    </div>
  );
}
