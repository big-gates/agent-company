import type { RuntimeEvent } from "@/features/runtime-control/model/runtime-types";

type ActivityMemoPresetGroup = {
  message: string;
  tokens: string[];
  matchesEvent?: (event: RuntimeEvent) => boolean;
};

export const ACTIVITY_MEMO_PRESET_GROUPS: ActivityMemoPresetGroup[] = [
  {
    message: "확인이 필요한 항목이 있어 점검하고 있어요.",
    matchesEvent: (event) => event.level === "warning" || event.riskLevel === "high",
    tokens: [
      "stderr",
      "error",
      "failed",
      "failure",
      "timeout",
      "실패",
      "오류",
      "예외",
      "반려",
      "blocked",
      "차단",
      "kill 실패",
    ],
  },
  {
    message: "다음 단계 진행을 위해 승인 상태를 확인하고 있어요.",
    tokens: [
      "approval",
      "승인",
      "requiresuserapproval",
      "user-confirmed",
      "pending",
      "대기",
    ],
  },
  {
    message: "요청을 받아 작업을 시작했어요.",
    tokens: [
      "자동 실행 준비",
      "실행 시작",
      "프로세스 시작",
      "착수",
      "run start",
      "start:",
    ],
  },
  {
    message: "작업 결과를 안전하게 정리하고 있어요.",
    tokens: [
      "후처리 시작",
      "후처리 완료",
      "stream-reader",
      "정리 중",
      "정리 완료",
    ],
  },
  {
    message: "작업을 마무리하고 결과를 정리하고 있어요.",
    tokens: [
      "실행 결과 요약",
      "자동 실행 완료",
      "status=success",
      "outcome=success",
      "실행 종료",
      "완료:",
    ],
  },
  {
    message: "변경 내용을 확인하고 다음 단계를 준비하고 있어요.",
    tokens: ["work 소스 변경 확인", "output artifact", "변경 확인", "변경 감지"],
  },
  {
    message: "보고서와 지식 기록을 반영하고 있어요.",
    tokens: ["ingest", "reindex", "rag", "report", "보고서", "output.md"],
  },
  {
    message: "새 지시를 팀에 전달하고 담당을 배정하고 있어요.",
    tokens: ["directive", "지시", "routed to orchestrator", "orchestrator"],
  },
];

export function matchesActivityMemoPresetGroup(
  event: RuntimeEvent,
  lowerMessage: string,
  group: ActivityMemoPresetGroup,
) {
  return (
    Boolean(group.matchesEvent?.(event)) ||
    group.tokens.some((token) => lowerMessage.includes(token))
  );
}
