import type { CommunicationLogEntry } from "@/features/communication-log/model/log-entry";

const wait = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

const logs: CommunicationLogEntry[] = [
  {
    id: "log-1",
    timestamp: new Date(Date.now() - 1000 * 60 * 3).toISOString(),
    agentName: "Codex Builder",
    level: "info",
    message: "에이전트 생성 폼 유효성 검증을 RHF + Zod로 적용했습니다.",
  },
  {
    id: "log-2",
    timestamp: new Date(Date.now() - 1000 * 60 * 8).toISOString(),
    agentName: "Gemini Analyst",
    level: "warning",
    message: "goal-board 차단 상태 카드가 2건으로 증가했습니다.",
  },
  {
    id: "log-3",
    timestamp: new Date(Date.now() - 1000 * 60 * 11).toISOString(),
    agentName: "Claude Strategist",
    level: "error",
    message: "role-template 동기화가 누락되어 재검토가 필요합니다.",
  },
];

export async function listCommunicationLogs(): Promise<CommunicationLogEntry[]> {
  await wait(120);

  return [...logs].sort((a, b) => b.timestamp.localeCompare(a.timestamp));
}
