import {useState, useMemo, useRef, useEffect} from "react";
import { useLoaderData } from "react-router-dom";
import { useQuery } from "@tanstack/react-query";

import { listAgents } from "@/features/agent-management/api/agents-api";
import { AgentCharacterCard } from "@/features/agent-management/ui/agent-character-card";
import { AgentCreateForm } from "@/features/agent-management/ui/agent-create-form";
import { AgentWindow } from "@/features/agent-management/ui/agent-window";
import { useTerminalStore } from "@/features/agent-management/store/terminal-store";
import { listCommunicationLogs } from "@/features/communication-log/api/logs-api";
import { listGoalCards } from "@/features/goal-board/api/goals-api";
import { getRuntimeStatus } from "@/features/runtime-control/api/runtime-api";
import { useRuntimeControlStore } from "@/features/runtime-control/store/runtime-control-store";
import { queryKeys } from "@/shared/api/query-keys";
import { usePageTitle } from "@/shared/ui/hooks/use-page-title";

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
  usePageTitle("Spatial Agent Canvas");
  const summary = useLoaderData() as Awaited<ReturnType<typeof dashboardLoader>>;
  const [isAddPanelOpen, setAddPanelOpen] = useState(false);
  const { workdir } = useRuntimeControlStore();
  
  // Spatial State
  const { zoom, setZoom, pan, setPan, openWindows } = useTerminalStore();
  const canvasRef = useRef<HTMLDivElement>(null);

  const agentsQuery = useQuery({
    queryKey: queryKeys.agents.list(),
    queryFn: listAgents,
  });

  const runtimeStatusQuery = useQuery({
    queryKey: queryKeys.runtime.status(workdir),
    queryFn: () => getRuntimeStatus(workdir),
    enabled: !!workdir,
  });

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
      if (e.ctrlKey || e.metaKey) {
        e.preventDefault();
        // Zoom centered on mouse
        const zoomSpeed = 0.008;
        const delta = -e.deltaY * zoomSpeed;
        setZoom(zoom + delta);
      } else {
        setPan({ x: pan.x - e.deltaX, y: pan.y - e.deltaY });
      }
    };

    canvas.addEventListener("wheel", handleWheelManual, { passive: false });
    return () => canvas.removeEventListener("wheel", handleWheelManual);
  }, [zoom, pan, setZoom, setPan]);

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

  const agentEventsMap = useMemo(() => {
    const events = runtimeStatusQuery.data?.events ?? [];
    const map: Record<string, any> = {};
    [...events].reverse().forEach(event => {
      if (!map[event.agent]) map[event.agent] = event;
    });
    return map;
  }, [runtimeStatusQuery.data?.events]);

  return (
    <div style={{ position: "relative", width: "100%", height: "100vh", overflow: "hidden" }}>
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
          {/* 에이전트 캐릭터 목록 (자유 드래그 가능) */}
          <div style={{ pointerEvents: "auto", position: "relative", padding: "40px" }}>
            {agentsQuery.data?.map((agent, index) => (
              <AgentCharacterCard 
                key={agent.id} 
                agent={agent} 
                latestEvent={agentEventsMap[agent.roleName]} 
              />
            ))}
          </div>

          {/* 열려있는 터미널 윈도우들 */}
          {agentsQuery.data?.map((agent) => (
            <AgentWindow 
              key={`window-${agent.id}`} 
              agent={agent} 
              logs={openWindows[agent.roleName]?.logs ?? []} 
            />
          ))}

        </div>

        {/* 에이전트 추가 버튼 (우상단 고정) */}
        <div
          style={{
            position: "fixed",
            top: "20px",
            right: "20px",
            zIndex: 220,
            display: "flex",
            flexDirection: "column",
            alignItems: "flex-end",
            gap: "12px",
          }}
        >
          <button 
            className="button" 
            style={{ 
              boxShadow: "0 4px 12px rgba(0,0,0,0.15)",
              fontWeight: "600",
              padding: "10px 20px"
            }} 
            onClick={() => setAddPanelOpen(true)}
          >
            ＋ 에이전트 추가
          </button>

          {isAddPanelOpen && (
            <section className="section-card add-agent-popover" style={{ width: "400px", maxWidth: "calc(100vw - 48px)" }}>
              <div className="add-agent-popover-header">
                <h3>새 에이전트</h3>
                <button
                  type="button"
                  className="add-agent-popover-close"
                  onClick={() => setAddPanelOpen(false)}
                  aria-label="에이전트 추가 닫기"
                >
                  ×
                </button>
              </div>
              <AgentCreateForm onSuccess={() => setAddPanelOpen(false)} />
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
