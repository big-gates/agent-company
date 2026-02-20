export type GoalStatus = "todo" | "in_progress" | "blocked" | "done";

export type GoalCard = {
  id: string;
  title: string;
  owner: string;
  priority: "P0" | "P1" | "P2";
  status: GoalStatus;
};

export const seedGoals: GoalCard[] = [
  {
    id: "goal-1",
    title: "Agent Registry 편집 UX 개선",
    owner: "Codex Builder",
    priority: "P1",
    status: "in_progress",
  },
  {
    id: "goal-2",
    title: "Goal Board 상태 전이 감사 로그 연결",
    owner: "Gemini Analyst",
    priority: "P0",
    status: "blocked",
  },
  {
    id: "goal-3",
    title: "Persona 템플릿 검증 자동화",
    owner: "Claude Strategist",
    priority: "P2",
    status: "todo",
  },
  {
    id: "goal-4",
    title: "Sentry/OTel 프론트 공통 초기화",
    owner: "Codex Builder",
    priority: "P1",
    status: "done",
  },
];
