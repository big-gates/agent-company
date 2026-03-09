import { STAGE_GUIDES } from "@/app/composition/dashboard/dashboard-stage-workflow";
import type { RuntimeEvent } from "@/features/runtime-control/model/runtime-types";
import { normalizeExecutionStage } from "@/features/runtime-control/model/runtime-stage";

export function toFriendlyActivityStageLabel(stage?: string | null) {
  if (!stage || !stage.trim()) {
    return "현재 업무";
  }

  const normalized = normalizeExecutionStage(stage);
  if (normalized) {
    return STAGE_GUIDES[normalized].label;
  }

  const upper = stage.toUpperCase();
  if (upper === "STDERR") {
    return "확인 필요한 업데이트";
  }

  if (upper === "STDOUT" || upper === "SYSTEM") {
    return "진행 공유";
  }

  return "현재 업무";
}

export function toFriendlyActivityHistoryLabel(event: RuntimeEvent) {
  const normalized = normalizeExecutionStage(event.stage);
  if (normalized) {
    return STAGE_GUIDES[normalized].label;
  }

  if (event.level === "warning" || event.riskLevel === "high") {
    return "확인 필요";
  }

  return "진행 메모";
}

function toFriendlyActivityMemoFallback(stage?: string | null) {
  const normalized = normalizeExecutionStage(stage);
  if (normalized === "PLAN") {
    return "목표와 실행 계획을 정리하고 있어요.";
  }
  if (normalized === "WORK") {
    return "실제 작업을 진행하고 있어요.";
  }
  if (normalized === "REVIEW") {
    return "작업 결과를 점검하고 있어요.";
  }
  if (normalized === "COMPOUND") {
    return "결과를 모아 다음 실행을 준비하고 있어요.";
  }
  return "진행 내용을 정리 중이에요.";
}

export function toFriendlyActivityMemo(event?: RuntimeEvent | null) {
  if (!event) {
    return "";
  }

  const raw = event.message?.trim() ?? "";
  if (!raw) {
    return toFriendlyActivityMemoFallback(event.stage);
  }

  const lower = raw.toLowerCase();
  const hasToken = (...tokens: string[]) =>
    tokens.some((token) => lower.includes(token));

  if (
    event.level === "warning" ||
    event.riskLevel === "high" ||
    hasToken(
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
    )
  ) {
    return "확인이 필요한 항목이 있어 점검하고 있어요.";
  }

  if (
    hasToken(
      "approval",
      "승인",
      "requiresuserapproval",
      "user-confirmed",
      "pending",
      "대기",
    )
  ) {
    return "다음 단계 진행을 위해 승인 상태를 확인하고 있어요.";
  }

  if (
    hasToken(
      "자동 실행 준비",
      "실행 시작",
      "프로세스 시작",
      "착수",
      "run start",
      "start:",
    )
  ) {
    return "요청을 받아 작업을 시작했어요.";
  }

  if (
    hasToken(
      "후처리 시작",
      "후처리 완료",
      "stream-reader",
      "정리 중",
      "정리 완료",
    )
  ) {
    return "작업 결과를 안전하게 정리하고 있어요.";
  }

  if (
    hasToken(
      "실행 결과 요약",
      "자동 실행 완료",
      "status=success",
      "outcome=success",
      "실행 종료",
      "완료:",
    )
  ) {
    return "작업을 마무리하고 결과를 정리하고 있어요.";
  }

  if (
    hasToken(
      "work 소스 변경 확인",
      "output artifact",
      "변경 확인",
      "변경 감지",
    )
  ) {
    return "변경 내용을 확인하고 다음 단계를 준비하고 있어요.";
  }

  if (hasToken("ingest", "reindex", "rag", "report", "보고서", "output.md")) {
    return "보고서와 지식 기록을 반영하고 있어요.";
  }

  if (hasToken("directive", "지시", "routed to orchestrator", "orchestrator")) {
    return "새 지시를 팀에 전달하고 담당을 배정하고 있어요.";
  }

  const cleaned = raw
    .replace(/\[(stdout|stderr|system|agent-company|rag-reindex)[^\]]*\]/gi, " ")
    .replace(
      /\b(?:requestId|workId|pid|durationMs|timeoutMs|startedAt|endedAt|label|outputDir|provider|stage|agent|status|detail|enforceWorkChange)=[^\s,)]+/g,
      " ",
    )
    .replace(/[`"'\\|<>]/g, " ")
    .replace(/\s+/g, " ")
    .trim();

  if (!cleaned) {
    return toFriendlyActivityMemoFallback(event.stage);
  }

  const looksTechnical =
    cleaned.includes("/") ||
    cleaned.includes("--") ||
    /\.(ts|tsx|js|jsx|rs|md|json|yaml|yml|toml)\b/i.test(cleaned) ||
    /\b(uv|npm|pnpm|cargo|python|node|pid|requestid|timeoutms|durationms)\b/i.test(
      cleaned,
    );

  if (looksTechnical) {
    return toFriendlyActivityMemoFallback(event.stage);
  }

  return cleaned;
}

export function toFriendlyOrgLevelLabel(level: string) {
  if (level === "orchestrator") {
    return "총괄";
  }

  if (level === "worker") {
    return "실행";
  }

  return level;
}

export function truncateMessage(value: string, max = 78) {
  if (value.length <= max) {
    return value;
  }

  return `${value.slice(0, max - 1)}…`;
}

export function formatRelativeTime(timestamp: string, nowMs: number) {
  const parsed = Date.parse(timestamp);
  if (!Number.isFinite(parsed)) {
    return "시간 미확인";
  }

  const diff = Math.max(0, nowMs - parsed);
  const sec = Math.floor(diff / 1000);

  if (sec < 5) return "방금 전";
  if (sec < 60) return `${sec}초 전`;

  const min = Math.floor(sec / 60);
  if (min < 60) return `${min}분 전`;

  const hour = Math.floor(min / 60);
  if (hour < 24) return `${hour}시간 전`;

  const day = Math.floor(hour / 24);
  return `${day}일 전`;
}

export function formatScalingDecision(decision: {
  roleType: string;
  action: string;
  delta: number;
}) {
  return `${decision.roleType}:${decision.action}(${decision.delta})`;
}
