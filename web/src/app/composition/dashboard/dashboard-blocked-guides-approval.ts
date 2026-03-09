import {
  createBlockedGuide,
  type BlockedGuideContext,
} from "./dashboard-blocked-guide-shared";
import type { BlockedGuide } from "./dashboard-blocked-guide-types";

export function buildApprovalBlockedGuide(
  context: BlockedGuideContext,
): BlockedGuide | null {
  switch (context.reasonCode) {
    case "approval-user-final":
      return createBlockedGuide(context, {
        typeLabel: "사용자 최종 승인 대기",
        headline: "최종 사용자 승인 단계라 자동으로 다음 단계로 넘어가지 않았습니다.",
        businessCause:
          "정책상 `COMPOUND -> CYCLE_END`는 사용자 확인이 필수라 자동 승인 없이 대기합니다.",
        actions: [
          "산출물/리스크 요약을 확인합니다.",
          "문제 없으면 승인 버튼으로 최종 승인합니다.",
          "보완 필요 시 아래 템플릿으로 추가 작업을 지시합니다.",
        ],
        templateHeader: "최종 승인 전 보완 요청",
        templateLines: [
          "최종 승인 전 보완 필요 항목 3가지를 우선순위로 정리해줘.",
          "각 항목의 수정 파일 경로와 검증 명령을 포함해줘.",
          "보완 완료 후 REVIEW 재검증 보고",
        ],
      });

    case "approval-transition":
      return createBlockedGuide(context, {
        typeLabel: "전환 승인 미완료",
        headline: "단계 전환 승인이 없어 실행이 대기 중입니다.",
        businessCause:
          "운영 모드 전결 매트릭스에서 요구하는 승인 이벤트가 아직 기록되지 않아 다음 단계 진입이 막혔습니다.",
        actions: [
          "현재 전환(from/to)과 승인 주체(orgLevel)를 확인합니다.",
          "승인 가능 주체로 승인 이벤트를 먼저 생성합니다.",
          "승인 기록 생성 후 자동 루프를 재개합니다.",
        ],
        templateHeader: "전환 승인 이벤트 생성 요청",
        templateLines: [
          "현재 전환에 필요한 approver orgLevel 확인",
          "승인 이벤트 생성 후 상태 스냅샷 재보고",
          "승인 반려 시 반려 사유와 대체 approver 제시",
        ],
      });

    case "approval-followup-directive":
      return createBlockedGuide(context, {
        typeLabel: "후속 Directive 미등록",
        headline: "사이클 종료 전에 필요한 후속 directive가 아직 등록되지 않았습니다.",
        businessCause:
          "split backlog 가드가 활성화된 작업은 후속 작업 directive 등록이 완료돼야 `CYCLE_END`로 진행됩니다.",
        actions: [
          "BLOCKED 메시지의 marker/hint를 기준으로 후속 directive를 등록합니다.",
          "후속 directive가 기록됐는지 확인합니다.",
          "등록 완료 후 승인 단계를 다시 진행합니다.",
        ],
        templateHeader: "후속 Directive 등록",
        templateLines: [
          "split backlog 후속 directive를 marker 형식에 맞춰 등록해줘.",
          "등록된 directiveId와 핵심 목표를 보고해줘.",
          "등록 확인 후 CYCLE_END 승인 재시도",
        ],
      });

    case "policy-reapproval":
      return createBlockedGuide(context, {
        typeLabel: "정책 변경 재승인 필요",
        headline: "정책 해시가 바뀌어 기존 승인이 무효화되었습니다.",
        businessCause:
          "운영 정책 변경 시 이전 승인 기록으로는 진행할 수 없어, 동일 전환에 대해 재승인이 필요합니다.",
        actions: [
          "변경된 정책 기준으로 위험도/범위를 재확인합니다.",
          "PLAN -> WORK 전환 승인을 다시 생성합니다.",
          "재승인 완료 후 실행을 재개합니다.",
        ],
        templateHeader: "정책 변경 재승인 요청",
        templateLines: [
          "정책 변경 영향 요약(범위/리스크) 보고",
          "PLAN->WORK 재승인 이벤트 생성",
          "재승인 완료 후 실행 재개",
        ],
      });

    case "policy-context-unavailable":
      return createBlockedGuide(context, {
        typeLabel: "정책 컨텍스트 읽기 실패",
        headline: "정책 컨텍스트를 읽지 못해 안전 모드로 차단되었습니다.",
        businessCause:
          "운영 정책/환경 컨텍스트가 없으면 승인 규칙을 계산할 수 없어 시스템이 보호 모드로 멈춥니다.",
        actions: [
          "workdir의 `.agentCompany/AGENTS.md` 및 정책 파일 접근성을 확인합니다.",
          "권한/경로 문제를 해결한 뒤 런타임을 재시작합니다.",
          "재시작 후 BLOCKED 해제 여부를 확인합니다.",
        ],
        templateHeader: "정책 컨텍스트 복구 점검",
        templateLines: [
          "정책 파일 경로/권한/파싱 가능 여부 점검",
          "복구 후 런타임 재시작 및 상태 보고",
          "BLOCKED 해제 확인 로그 첨부",
        ],
      });

    case "approval-matrix-unavailable":
      return createBlockedGuide(context, {
        typeLabel: "전결 매트릭스 로딩 실패",
        headline: "승인 매트릭스를 읽지 못해 단계 전환 검증이 중단됐습니다.",
        businessCause:
          "전결 표를 읽지 못하면 누가 승인 가능한지 판단할 수 없어 자동 진행이 차단됩니다.",
        actions: [
          "AGENTS.md 전결 매트릭스 섹션 형식이 유지되는지 확인합니다.",
          "파싱 오류 수정 후 런타임을 재시작합니다.",
          "승인 규칙 로딩 성공 로그를 확인합니다.",
        ],
        templateHeader: "승인 매트릭스 복구",
        templateLines: [
          "AGENTS.md 전결 매트릭스 파싱 오류 점검/수정",
          "복구 후 runtime status 재확인",
          "승인 규칙 로딩 성공 증빙 첨부",
        ],
      });

    case "agent-routing-missing":
      return createBlockedGuide(context, {
        typeLabel: "에이전트 라우팅 대상 없음",
        headline: "현재 workdir에 등록된 에이전트가 없어 작업을 배정할 수 없습니다.",
        businessCause:
          "실행 단계별 담당 에이전트가 비어 있으면 런타임은 작업 분배를 할 수 없어 BLOCKED 처리합니다.",
        actions: [
          "현재 workdir에 orchestrator/worker 에이전트를 최소 1명 이상 등록합니다.",
          "필요 역할이 누락됐는지 org 차트를 확인합니다.",
          "등록 후 동일 작업을 재실행합니다.",
        ],
        templateHeader: "에이전트 등록 후 재실행",
        templateLines: [
          "workdir 대상 에이전트 등록(최소 orchestrator 1명)",
          "역할별 라우팅 가능 여부 확인",
          "등록 완료 후 WORK 재실행",
        ],
      });

    default:
      return null;
  }
}
