import {
  createBlockedGuide,
  type BlockedGuideContext,
} from "./dashboard-blocked-guide-shared";
import type { BlockedGuide } from "./dashboard-blocked-guide-types";

export function buildExecutionBlockedGuide(
  context: BlockedGuideContext,
): BlockedGuide | null {
  switch (context.reasonCode) {
    case "template-path-forbidden":
      return createBlockedGuide(context, {
        typeLabel: "금지 경로 수정 시도",
        headline: "런타임 금지 템플릿 경로를 수정해 작업이 차단됐습니다.",
        businessCause:
          "root 템플릿(`knowledge-base/`, `rag-agent-core/`) 직접 수정은 운영 정책상 차단되며 outputDir/.agentCompany 경로를 사용해야 합니다.",
        actions: [
          "수정 대상을 workdir 내 허용 경로로 재지정합니다.",
          "템플릿 변경이 필요하면 .agentCompany 경로 기반으로 지시를 바꿉니다.",
          "허용 경로 목록 확인 후 WORK를 재실행합니다.",
        ],
        templateHeader: "경로 정책 맞춤 재실행",
        templateLines: [
          "금지 경로(knowledge-base/, rag-agent-core/) 직접 수정 금지",
          "허용 경로(필수): <path1>, <path2>",
          "경로 정정 후 WORK 재실행 및 결과 보고",
        ],
      });

    case "git-state-unavailable":
      return createBlockedGuide(context, {
        typeLabel: "Git 상태 판독 실패",
        headline: "git 상태를 읽지 못해 소스 변경 검증이 중단됐습니다.",
        businessCause:
          "WORK 품질 게이트는 git 상태 비교를 사용하므로, 저장소 상태 확인 실패 시 안전하게 차단됩니다.",
        actions: [
          "현재 저장소 경로와 브랜치 상태를 확인합니다.",
          "동시에 실행 중인 작업 수를 줄여 단일 작업으로 재시도합니다.",
          "기준 커밋/변경 파일/검증 로그를 포함해 다시 보고받습니다.",
        ],
        templateHeader: "Git 상태 복구 후 재검증",
        templateLines: [
          "현재 브랜치/HEAD 커밋/변경 파일 목록을 보고해줘.",
          "WORK 검증 명령 재실행 결과를 첨부해줘.",
          `${context.transitionLabel} 재승인 요청`,
        ],
      });

    case "cli-timeout":
      return createBlockedGuide(context, {
        typeLabel: "자동 실행 타임아웃",
        headline: "자동 실행 시간이 제한을 넘어 프로세스가 중단됐습니다.",
        businessCause:
          "장시간 실행/루프/대형 인덱싱 등으로 timeoutMs를 초과하면 시스템이 강제 종료해 BLOCKED 됩니다.",
        actions: [
          "이번 작업 범위를 쪼개어 지시합니다.",
          "필요하면 timeout 설정을 조정합니다.",
          "재실행 시 중간 산출물을 남기도록 지시합니다.",
        ],
        templateHeader: "타임아웃 회피 재실행",
        templateLines: [
          "작업을 2~3개 하위 단계로 분할",
          "각 단계 종료 기준과 검증 명령 명시",
          "단계별 완료 보고 후 다음 단계 진행",
        ],
      });

    case "cli-cancelled":
      return createBlockedGuide(context, {
        typeLabel: "자동 실행 취소",
        headline: "실행이 수동/시스템 취소되어 현재 단계가 중단됐습니다.",
        businessCause:
          "취소 이벤트가 발생하면 실행 결과 무결성이 보장되지 않아 BLOCKED 상태로 안전 정지됩니다.",
        actions: [
          "취소 원인(사용자/시스템)을 확인합니다.",
          "중간 산출물의 유효성을 검토합니다.",
          "필요 시 동일 범위로 재실행합니다.",
        ],
        templateHeader: "취소 후 재실행",
        templateLines: [
          "취소 원인과 영향 범위 보고",
          "중간 산출물 재사용 가능 여부 판단",
          "재실행 계획(범위/검증) 제시",
        ],
      });

    case "cli-nonzero":
      return createBlockedGuide(context, {
        typeLabel: "명령 비정상 종료",
        headline: "자동 실행 명령이 non-zero exit로 실패했습니다.",
        businessCause:
          "실행 커맨드가 에러 종료되면 결과 신뢰성을 보장할 수 없어 승인 단계로 넘어가지 않습니다.",
        actions: [
          "실패한 명령과 종료 코드(exit code)를 확인합니다.",
          "실패 원인을 수정한 뒤 동일 검증 명령을 재실행합니다.",
          "성공 로그를 첨부해 재승인 요청합니다.",
        ],
        templateHeader: "명령 실패 원인 수정",
        templateLines: [
          "실패 명령/exit code/오류 로그 요약",
          "수정 대상 파일 및 조치 내용 정리",
          "재검증 성공 로그 첨부 후 재승인 요청",
        ],
      });

    case "cli-provider-missing":
      return createBlockedGuide(context, {
        typeLabel: "Provider CLI 미설치",
        headline: "필수 AI CLI가 설치되지 않아 자동 실행이 시작되지 않았습니다.",
        businessCause:
          "에이전트 타입에 필요한 실행 바이너리가 없으면 WORK/REVIEW 자동 실행 자체가 불가능합니다.",
        actions: [
          "해당 provider CLI 설치 여부를 확인합니다.",
          "설치 후 PATH 인식 상태를 확인합니다.",
          "런타임에서 동일 작업을 재실행합니다.",
        ],
        templateHeader: "CLI 설치 후 재실행",
        templateLines: [
          "필수 provider CLI 설치 및 버전 확인",
          "실행 환경 PATH 점검",
          "동일 단계 재실행 후 로그 보고",
        ],
      });

    case "cli-spawn-failed":
      return createBlockedGuide(context, {
        typeLabel: "프로세스 시작 실패",
        headline: "자동 실행 프로세스 생성 단계에서 실패했습니다.",
        businessCause:
          "OS 리소스/권한/실행 파일 문제로 프로세스를 띄우지 못하면 시스템이 즉시 BLOCKED 처리합니다.",
        actions: [
          "실행 바이너리 권한과 실행 경로를 확인합니다.",
          "동시 실행 수를 낮춰 리소스 여유를 확보합니다.",
          "환경 점검 후 재실행합니다.",
        ],
        templateHeader: "프로세스 생성 실패 복구",
        templateLines: [
          "실행 경로/권한/시스템 리소스 점검",
          "동시 실행 수 제한 후 재시도",
          "복구 결과와 재실행 로그 보고",
        ],
      });

    default:
      return null;
  }
}
