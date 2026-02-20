import { useState, useMemo, useRef } from "react";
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
import { RuntimeControlPanel } from "@/features/runtime-control/ui/runtime-control-panel";
import { useRuntimeControlStore } from "@/features/runtime-control/store/runtime-control-store";
import { queryKeys } from "@/shared/api/query-keys";
import { PageShell } from "@/shared/ui/components/page-shell";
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

  // Handle Canvas Pan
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

  const handleWheel = (e: React.WheelEvent) => {
    if (e.ctrlKey || e.metaKey) {
      e.preventDefault();
      setZoom(zoom - e.deltaY * 0.001);
    } else {
      setPan({ x: pan.x - e.deltaX, y: pan.y - e.deltaY });
    }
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
    <PageShell 
      title="에이전트 캔버스" 
      description="에이전트를 자유롭게 배치하고 다중 터미널로 실시간 소통하세요. Ctrl+휠로 확대/축소 가능합니다."
      actions={
        <div className="row">
          <button className="button secondary" onClick={() => setAddPanelOpen(!isAddPanelOpen)}>
            {isAddPanelOpen ? "닫기" : "에이전트 추가"}
          </button>
        </div>
      }
    >
      {isAddPanelOpen && (
        <section className="section-card" style={{ marginBottom: "20px" }}>
          <AgentCreateForm onSuccess={() => setAddPanelOpen(false)} />
        </section>
      )}

      <div 
        className="canvas-container" 
        ref={canvasRef}
        onMouseDown={handleMouseDown}
        onWheel={handleWheel}
      >
        <div 
          className="canvas-content"
          style={{ 
            transform: `translate(${pan.x}px, ${pan.y}px) scale(${zoom})`,
          }}
        >
          {/* 에이전트 캐릭터 목록 (고정된 위치 혹은 드래그 가능하게 배치 가능) */}
          <div className="agent-character-grid" style={{ pointerEvents: "auto", display: "flex", gap: "20px", padding: "40px" }}>
            {agentsQuery.data?.map((agent) => (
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

          {/* 런타임 컨트롤 패널도 캔버스 위에 배치 */}
          <div style={{ position: "absolute", left: "40px", top: "250px", width: "400px" }}>
            <RuntimeControlPanel />
          </div>
        </div>

        {/* 캔버스 컨트롤 UI (화면 고정) */}
        <div className="canvas-controls">
          <div className="zoom-indicator">{Math.round(zoom * 100)}%</div>
          <button className="button secondary" style={{ padding: "4px 8px" }} onClick={() => setZoom(zoom + 0.1)}>+</button>
          <button className="button secondary" style={{ padding: "4px 8px" }} onClick={() => setZoom(zoom - 0.1)}>-</button>
          <button className="button secondary" style={{ padding: "4px 8px" }} onClick={() => { setZoom(1); setPan({ x: 0, y: 0 }); }}>초기화</button>
        </div>
      </div>
    </PageShell>
  );
}
