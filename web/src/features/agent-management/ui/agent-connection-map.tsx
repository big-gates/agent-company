import { useMemo } from "react";
import type { Agent } from "@/features/agent-management/model/types";
import type { WindowPosition, ElementSize } from "@/features/agent-management/store/terminal-store";

type AgentConnectionMapProps = {
  agents: Agent[];
  positions: Record<string, WindowPosition>;
  sizes: Record<string, ElementSize>;
  reportingPulses?: Array<{ from: string; to: string; id: string }>;
};

const BRANCH_COLORS = [
  "#818cf8", // Indigo
  "#34d399", // Emerald
  "#fbbf24", // Amber
  "#f87171", // Rose
  "#60a5fa", // Blue
  "#a78bfa", // Violet
];

export function AgentConnectionMap({ agents, positions, sizes, reportingPulses = [] }: AgentConnectionMapProps) {
  // 1. 각 Chief(Root)별로 브랜치 컬러 할당
  const branchColorMap = useMemo(() => {
    const chiefs = agents.filter(a => a.orgLevel === "chief");
    const colorMap: Record<string, string> = {};
    
    chiefs.forEach((chief, index) => {
      const color = BRANCH_COLORS[index % BRANCH_COLORS.length];
      colorMap[chief.id] = color;
      
      // 해당 Chief의 모든 후손(Leads, Members) 찾기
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
  }, [agents]);

  // 2. 연결선(Path) 데이터 생성
  const connections = useMemo(() => {
    return agents
      .filter(agent => agent.reportsTo && positions[agent.reportsTo] && positions[agent.id])
      .map(agent => {
        const parentId = agent.reportsTo!;
        const parentPos = positions[parentId];
        const parentSize = sizes[parentId] || { width: 453, height: 553 };
        const childPos = positions[agent.id];
        const childSize = sizes[agent.id] || { width: 453, height: 553 };

        // 부모의 하단 중앙 -> 자식의 상단 중앙 연결
        const startX = parentPos.x + parentSize.width / 2;
        const startY = parentPos.y + parentSize.height;
        const endX = childPos.x + childSize.width / 2;
        const endY = childPos.y;

        const color = branchColorMap[agent.id] || "rgba(255, 255, 255, 0.1)";
        
        // 부드러운 베지어 곡선 계산
        const midY = (startY + endY) / 2;
        const path = `M ${startX} ${startY} C ${startX} ${midY}, ${endX} ${midY}, ${endX} ${endY}`;
        const reversePath = `M ${endX} ${endY} C ${endX} ${midY}, ${startX} ${midY}, ${startX} ${startY}`;

        return { id: `${parentId}-${agent.id}`, path, reversePath, color, parentId, childId: agent.id };
      });
  }, [agents, positions, sizes, branchColorMap]);

  return (
    <svg 
      style={{ 
        position: "absolute", 
        top: 0, 
        left: 0, 
        width: "100%", 
        height: "100%", 
        pointerEvents: "none",
        zIndex: 0,
        overflow: "visible"
      }}
    >
      <defs>
        <filter id="packet-glow" x="-50%" y="-50%" width="200%" height="200%">
          <feGaussianBlur stdDeviation="2" result="blur" />
          <feComposite in="SourceGraphic" in2="blur" operator="over" />
        </filter>
      </defs>
      {connections.map(conn => (
        <g key={conn.id}>
          {/* 외곽 글로우 라인 */}
          <path
            d={conn.path}
            fill="none"
            stroke={conn.color}
            strokeWidth="4"
            strokeOpacity="0.1"
          />
          {/* 메인 연결선 */}
          <path
            id={`path-${conn.id}`}
            d={conn.path}
            fill="none"
            stroke={conn.color}
            strokeWidth="1"
            strokeOpacity="0.3"
            strokeDasharray="4,4"
          >
            <animate
              attributeName="stroke-dashoffset"
              from="100"
              to="0"
              dur="15s"
              repeatCount="indefinite"
            />
          </path>

          {/* 실시간 보고 패킷 애니메이션 (하급자 -> 상급자) */}
          {reportingPulses
            .filter(p => p.from === conn.childId && p.to === conn.parentId)
            .map(pulse => (
              <circle key={pulse.id} r="4" fill={conn.color} filter="url(#packet-glow)">
                <animateMotion
                  dur="1.5s"
                  path={conn.reversePath}
                  rotate="auto"
                  fill="freeze"
                />
                <animate
                  attributeName="opacity"
                  values="0;1;1;0"
                  keyTimes="0;0.2;0.8;1"
                  dur="1.5s"
                  fill="freeze"
                />
                <animate
                  attributeName="r"
                  values="3;6;3"
                  dur="1.5s"
                  repeatCount="indefinite"
                />
              </circle>
            ))}
        </g>
      ))}
    </svg>
  );
}
