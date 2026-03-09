import {
  createBlockedGuide,
  type BlockedGuideContext,
} from "./dashboard-blocked-guide-shared";
import type { BlockedGuide } from "./dashboard-blocked-guide-types";

export function buildVerificationBlockedGuide(
  context: BlockedGuideContext,
): BlockedGuide | null {
  switch (context.reasonCode) {
    case "structured-fields-missing":
      return createBlockedGuide(context, {
        typeLabel: "승인 이벤트 필드 누락",
        headline: "승인 전환 필드가 누락되어 오작동 방지 잠금이 걸렸습니다.",
        businessCause:
          "approval 이벤트의 필수 필드가 비어 있어, 잘못된 승인 진행을 막기 위해 시스템이 대기 상태로 전환했습니다.",
        actions: [
          "transitionKey/fromStage/toStage/requiresUserApproval 필드가 모두 채워진 새 BLOCKED 이벤트를 다시 생성합니다.",
          "대시보드 카드에서 전환 정보가 정상 표시되는지 확인합니다.",
          "필드 보강 후 승인 검증을 다시 실행합니다.",
        ],
        templateHeader: "STRUCTURED 필드 보강 요청",
        templateLines: [
          "누락 없이 전달할 필드: transitionKey, fromStage, toStage, requiresUserApproval",
          "필드 보강 이벤트 생성 후 승인 재검증을 실행해줘.",
        ],
      });

    case "lead-handoff-invalid":
      return createBlockedGuide(context, {
        typeLabel: "핸드오프 포맷 오류",
        headline: "산출물 포맷이 표준과 달라 worker 실행이 차단됐습니다.",
        businessCause:
          "worker 파싱 안정성을 위해 산출물 3종(work-breakdown/worker-handoff/verification-plan)에 필수 섹션/표가 없으면 WORK가 중단됩니다.",
        actions: [
          "work-breakdown.md: Scope Matrix, File Lock Strategy 섹션을 채웁니다.",
          "worker-handoff.md: Delegation Matrix, Escalation Rules 섹션을 채웁니다.",
          "verification-plan.md: Command Matrix, Failure Handling 섹션을 채웁니다.",
        ],
        templateHeader: "핸드오프 문서 보강",
        templateLines: [
          "outputDir의 work-breakdown/worker-handoff/verification-plan 3개 문서를 표준 포맷으로 보강",
          "각 문서의 필수 섹션/표 헤더를 포함",
          "보강 후 WORK 재실행",
        ],
      });

    case "verification-command-missing":
      return createBlockedGuide(context, {
        typeLabel: "검증 명령 추론 실패",
        headline: "실행 가능한 검증 명령을 찾지 못해 WORK가 차단됐습니다.",
        businessCause:
          "targetFiles와 프로젝트 설정(Cargo.toml/package.json/pytest 설정) 기반으로 검증 명령을 만들지 못하면 품질 게이트를 통과할 수 없습니다.",
        actions: [
          "directive의 verificationCommands를 직접 명시합니다.",
          "targetFiles 경로와 언어별 설정 파일 존재 여부를 확인합니다.",
          "명령을 수동 실행해 통과를 확인한 뒤 재시도합니다.",
        ],
        templateHeader: "검증 명령 수동 지정",
        templateLines: [
          "verificationCommands(필수): <command1>, <command2>",
          "targetFiles(필수): <path1>, <path2>",
          "명령 실행 결과 첨부 후 WORK 재실행",
        ],
      });

    case "verification-target-files-empty":
      return createBlockedGuide(context, {
        typeLabel: "targetFiles 누락",
        headline: "검증 명령 추론에 필요한 targetFiles가 비어 있습니다.",
        businessCause:
          "targetFiles가 없으면 스코프 기반 검증 명령을 만들 수 없어 WORK 단계가 차단됩니다.",
        actions: [
          "수정 대상 파일 경로를 targetFiles에 반드시 입력합니다.",
          "glob 대신 실제 경로 기준으로 작성합니다.",
          "verificationCommands도 함께 명시해 재시도합니다.",
        ],
        templateHeader: "targetFiles/검증 명령 보강",
        templateLines: [
          "targetFiles(필수): <path1>, <path2>",
          "verificationCommands(필수): <command1>, <command2>",
          "보강 후 WORK 재실행",
        ],
      });

    case "verification-rust-config-missing":
      return createBlockedGuide(context, {
        typeLabel: "Rust 검증 설정 누락",
        headline: "Rust 파일이 감지됐지만 Cargo.toml을 찾지 못했습니다.",
        businessCause:
          "Rust 타겟 변경 시 Cargo.toml 기반 검증 명령이 필요하며, 설정 파일 부재 시 자동 검증이 불가능합니다.",
        actions: [
          "작업 루트 또는 타겟 상위 경로에 Cargo.toml 존재 여부를 확인합니다.",
          "필요 시 verificationCommands에 `cargo test ...`를 직접 지정합니다.",
          "경로/명령 수정 후 재실행합니다.",
        ],
        templateHeader: "Rust 검증 경로 정정",
        templateLines: [
          "Rust targetFiles 경로와 Cargo.toml 위치 점검",
          "verificationCommands에 cargo test 명령 수동 지정",
          "재실행 후 결과 보고",
        ],
      });

    case "verification-node-config-missing":
    case "verification-node-scripts-missing":
      return createBlockedGuide(context, {
        typeLabel: "Node 검증 설정 누락",
        headline: "Node 검증 스크립트를 찾지 못해 WORK가 차단됐습니다.",
        businessCause:
          "package.json 또는 scripts(typecheck/check/test)가 없으면 자동 검증 명령을 구성할 수 없습니다.",
        actions: [
          "타겟 경로 상위의 package.json 존재 여부를 확인합니다.",
          "scripts에 typecheck/check/test 중 하나를 정의합니다.",
          "verificationCommands를 수동 지정해 즉시 실행합니다.",
        ],
        templateHeader: "Node 검증 스크립트 보강",
        templateLines: [
          "package.json scripts(typecheck/check/test) 점검",
          "verificationCommands 수동 지정",
          "명령 실행 결과 포함해 WORK 재실행",
        ],
      });

    case "verification-python-config-missing":
      return createBlockedGuide(context, {
        typeLabel: "Python 검증 설정 누락",
        headline: "Python 검증 설정을 찾지 못해 WORK가 차단됐습니다.",
        businessCause:
          "pyproject.toml/pytest.ini 등 pytest 실행 근거가 없으면 자동 검증 명령을 안전하게 만들 수 없습니다.",
        actions: [
          "pyproject.toml 또는 pytest 설정 파일 존재 여부를 확인합니다.",
          "verificationCommands에 pytest 명령을 수동 지정합니다.",
          "명령 실행 결과를 첨부해 재실행합니다.",
        ],
        templateHeader: "Python 검증 명령 지정",
        templateLines: [
          "pytest 설정 파일 위치 확인",
          "verificationCommands에 python -m pytest ... 지정",
          "실행 결과 첨부 후 WORK 재실행",
        ],
      });

    case "work-source-missing":
      return createBlockedGuide(context, {
        typeLabel: "WORK 변경 증빙 부족",
        headline: "실제 소스 변경 증빙이 부족해 WORK 완료가 반려됐습니다.",
        businessCause:
          "출력 로그만 있고 프로젝트 소스 변경이 확인되지 않으면 품질 게이트가 다음 단계 진행을 차단합니다.",
        actions: [
          "이번 실행에서 수정한 실제 소스 파일 경로를 명시합니다.",
          "변경 목적과 검증 결과를 함께 첨부합니다.",
          "증빙을 포함해 동일 workId로 재승인 요청합니다.",
        ],
        templateHeader: "WORK 증빙 보강 후 재승인",
        templateLines: [
          "실제 소스 변경 파일(필수): <path1>, <path2>",
          "파일별 변경 목적(필수): <path1 purpose>, <path2 purpose>",
          "검증 명령/결과(필수): <command1>, <command2>",
          `${context.transitionLabel} 승인 재요청`,
        ],
      });

    default:
      return null;
  }
}
