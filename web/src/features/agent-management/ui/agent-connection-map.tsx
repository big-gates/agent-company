import { useMemo } from "react";
import type { Agent } from "@/features/agent-management/model/types";
import type { WindowPosition, ElementSize } from "@/features/agent-management/store/terminal-store";

type AgentConnectionMapProps = {
  agents: Agent[];
  positions: Record<string, WindowPosition>;
  sizes: Record<string, ElementSize>;
  reportingPulses?: Array<{ from: string; to: string; id: string }>;
  commandPulses?: Array<{ from: string; to: string; id: string }>;
};

const BRANCH_COLORS = [
  "#818cf8", // Indigo
  "#34d399", // Emerald
  "#fbbf24", // Amber
  "#f87171", // Rose
  "#60a5fa", // Blue
  "#a78bfa", // Violet
];

export function AgentConnectionMap({ 
  agents, 
  positions, 
  sizes, 
  reportingPulses = [],
  commandPulses = [] 
}: AgentConnectionMapProps) {
  // 1. groupId별로 브랜치 컬러 할당
  const branchColorMap = useMemo(() => {
    const groupIds = Array.from(new Set(agents.map(a => a.groupId).filter(Boolean)));
    const colorMap: Record<string, string> = {};
    
    groupIds.forEach((groupId, index) => {
      const color = BRANCH_COLORS[index % BRANCH_COLORS.length];
      agents.filter(a => a.groupId === groupId).forEach(agent => {
        colorMap[agent.id] = color;
      });
    });
    
    return colorMap;
  }, [agents]);

  // 2. 연결선(Path) 데이터 생성
  const { hierarchyConnections, peerConnections } = useMemo(() => {
    const hConns: any[] = [];
    const pConns: any[] = [];

    // 계층 구조 그룹화 (동료 찾기용)
    const teamGroups: Record<string, Agent[]> = {};
    agents.forEach(agent => {
      if (agent.reportsTo) {
        if (!teamGroups[agent.reportsTo]) teamGroups[agent.reportsTo] = [];
        teamGroups[agent.reportsTo].push(agent);
      }
    });

    agents.forEach(agent => {
      const pos = positions[agent.id];
      const size = sizes[agent.id] || { width: 453, height: 553 };
      if (!pos) return;

      // A. 지휘 계통 연결 (자식 -> 부모)
      if (agent.reportsTo && positions[agent.reportsTo]) {
        const parentId = agent.reportsTo;
        const parentPos = positions[parentId];
        const parentSize = sizes[parentId] || { width: 453, height: 553 };

        const startX = parentPos.x + parentSize.width / 2;
        const startY = parentPos.y + parentSize.height;
        const endX = pos.x + size.width / 2;
        const endY = pos.y;

        const color = branchColorMap[agent.id] || "rgba(255, 255, 255, 0.1)";
        const midY = (startY + endY) / 2;
        
        hConns.push({
          id: `h-${parentId}-${agent.id}`,
          path: `M ${startX} ${startY} C ${startX} ${midY}, ${endX} ${midY}, ${endX} ${endY}`,
          reversePath: `M ${endX} ${endY} C ${endX} ${midY}, ${startX} ${midY}, ${startX} ${startY}`,
          color,
          parentId,
          childId: agent.id
        });
      }
    });

    // B. 동료 간 협업망 연결 (Peer-to-Peer)
    Object.values(teamGroups).forEach(members => {
      for (let i = 0; i < members.length; i++) {
        for (let j = i + 1; j < members.length; j++) {
          const m1 = members[i]!;
          const m2 = members[j]!;
          if (positions[m1.id] && positions[m2.id]) {
            const p1 = positions[m1.id]!;
            const s1 = sizes[m1.id] || { width: 453, height: 553 };
            const p2 = positions[m2.id]!;
            const s2 = sizes[m2.id] || { width: 453, height: 553 };

            // 각 카드의 중앙끼리 연결
            const x1 = p1.x + s1.width / 2;
            const y1 = p1.y + s1.height / 2;
            const x2 = p2.x + s2.width / 2;
            const y2 = p2.y + s2.height / 2;

            pConns.push({
              id: `p-${m1.id}-${m2.id}`,
              path: `M ${x1} ${y1} L ${x2} ${y2}`,
              color: branchColorMap[m1.id] || "rgba(255, 255, 255, 0.1)"
            });
          }
        }
      }
    });

    return { hierarchyConnections: hConns, peerConnections: pConns };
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
        {/* 강한 네온 글로우 필터 */}
        <filter id="neural-glow" x="-100%" y="-100%" width="300%" height="300%">
          <feGaussianBlur stdDeviation="4" result="blur" />
          <feFlood floodColor="white" floodOpacity="0.3" result="flood" />
          <feComposite in="flood" in2="blur" operator="in" result="softGlow" />
          <feMerge>
            <feMergeNode in="softGlow" />
            <feMergeNode in="SourceGraphic" />
          </feMerge>
        </filter>
        
        <filter id="packet-glow" x="-50%" y="-50%" width="200%" height="200%">
          <feGaussianBlur stdDeviation="3" result="blur" />
          <feComposite in="SourceGraphic" in2="blur" operator="over" />
        </filter>
      </defs>

      {/* 동료 협업망 (Peer-to-Peer) - 두께 및 존재감 강화 */}
      {peerConnections.map(conn => (
        <path
          key={conn.id}
          d={conn.path}
          fill="none"
          stroke={conn.color}
          strokeWidth="2.5"
          strokeOpacity="0.2"
          strokeDasharray="4,8"
        />
      ))}

      {/* 지휘 계통 연결선 (Hierarchy) - 초대형 네온 효과 */}
      {hierarchyConnections.map(conn => (
        <g key={conn.id}>
          {/* 1. 배경 글로우 (초광대역 발광) */}
          <path
            d={conn.path}
            fill="none"
            stroke={conn.color}
            strokeWidth="15"
            strokeOpacity="0.12"
            filter="blur(10px)"
          />
          {/* 2. 메인 네온 라인 (두껍고 선명하게) */}
          <path
            id={`path-${conn.id}`}
            d={conn.path}
            fill="none"
            stroke={conn.color}
            strokeWidth="5"
            strokeOpacity="0.7"
            filter="url(#neural-glow)"
          />
          {/* 3. 흐르는 데이터 입자 (강렬한 흐름) */}
          <path
            d={conn.path}
            fill="none"
            stroke="white"
            strokeWidth="2"
            strokeOpacity="0.5"
            strokeDasharray="3,12"
          >
            <animate
              attributeName="stroke-dashoffset"
              from="100"
              to="0"
              dur="2.5s"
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

          {/* 실시간 지시 패킷 애니메이션 (상급자 -> 하급자) */}
          {commandPulses
            .filter(p => p.from === conn.parentId && p.to === conn.childId)
            .map(pulse => (
              <circle key={pulse.id} r="5" fill="white" filter="url(#packet-glow)">
                <animateMotion
                  dur="1s"
                  path={conn.path}
                  rotate="auto"
                  fill="freeze"
                />
                <animate
                  attributeName="opacity"
                  values="0;1;1;0"
                  keyTimes="0;0.1;0.9;1"
                  dur="1s"
                  fill="freeze"
                />
                <animate
                  attributeName="r"
                  values="4;8;4"
                  dur="1s"
                  repeatCount="indefinite"
                />
              </circle>
            ))}
        </g>
      ))}
    </svg>
  );
}
