import type { StageInboxItem } from "@/app/composition/dashboard/stage/dashboard-stage-workflow-core";
import { classifyBlockedReason } from "./dashboard-blocked-guide-classifier";
import {
  createBlockedGuide,
  type BlockedGuideContext,
} from "./dashboard-blocked-guide-shared";
import { buildApprovalBlockedGuide } from "./dashboard-blocked-guides-approval";
import { buildExecutionBlockedGuide } from "./dashboard-blocked-guides-execution";
import { buildVerificationBlockedGuide } from "./dashboard-blocked-guides-verification";
import type { BlockedGuide } from "./dashboard-blocked-guide-types";

function createBlockedGuideContext(item: StageInboxItem): BlockedGuideContext {
  const rawReason = item.rawReason?.trim() || item.reason.trim();
  const reasonSummary = rawReason || "차단 원인 메시지가 전달되지 않았습니다.";

  return {
    item,
    reasonCode: classifyBlockedReason(item),
    reasonSummary,
    transitionLabel:
      item.fromStage && item.toStage ? `${item.fromStage} -> ${item.toStage}` : "BLOCKED",
    workTitle: item.title?.trim() || item.workId,
  };
}

export function buildBlockedGuide(item: StageInboxItem): BlockedGuide {
  const context = createBlockedGuideContext(item);

  return (
    buildVerificationBlockedGuide(context) ??
    buildApprovalBlockedGuide(context) ??
    buildExecutionBlockedGuide(context) ??
    createBlockedGuide(context, {
      typeLabel: "기타 정책/실행 예외",
      headline: "실행 정책 검증 중 예외가 발생해 대기 상태로 전환됐습니다.",
      businessCause:
        "현재 메시지만으로는 특정 유형 판별이 어려워, 원인 요약과 재실행 조건을 명확히 지정해야 빠르게 해제됩니다.",
      actions: [
        "원인 로그를 한 줄로 요약해 공유합니다.",
        "재실행 범위(파일/명령/완료기준)를 다시 지정합니다.",
        "재실행 후 증빙 로그를 첨부해 재승인 요청합니다.",
      ],
      templateHeader: "BLOCKED 원인 정리 후 재실행",
      templateLines: [
        "원인 분석 1문장 + 즉시 조치 3가지",
        "수정 파일 경로/검증 명령/완료기준 명시",
        `${context.transitionLabel} 재승인 요청`,
      ],
    })
  );
}
