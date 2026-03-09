import type { ExecutionStage } from "@/features/runtime-control/model/runtime-stage";

export const STAGE_GUIDES: Record<
  ExecutionStage,
  {
    label: string;
    owner: string;
    ceoAction: string;
    checklist: string[];
  }
> = {
  PLAN: {
    label: "계획 확정",
    owner: "Chief",
    ceoAction: "목표/범위/DoD를 확정하고 리스크 수준을 명시해 실행 진입을 승인합니다.",
    checklist: [
      "목표와 완료 기준(DoD)이 명확한가?",
      "범위 제외 항목이 정의됐는가?",
      "승인 후 WORK 진입 책임자가 지정됐는가?",
    ],
  },
  WORK: {
    label: "실행",
    owner: "Lead/Member",
    ceoAction: "실행 로그와 산출물을 확인하고 병목이나 리스크를 즉시 제거합니다.",
    checklist: [
      "실제 코드/문서 변경이 발생했는가?",
      "검증 명령과 결과가 남았는가?",
      "차단 이슈가 있으면 책임 팀이 지정됐는가?",
    ],
  },
  REVIEW: {
    label: "검증",
    owner: "Chief/Lead",
    ceoAction: "결과 증빙을 검토하고 승인 또는 재작업 지시를 명확히 내립니다.",
    checklist: [
      "검증 증빙(테스트/로그/리뷰 코멘트)이 충분한가?",
      "회귀/보안/운영 리스크가 해소됐는가?",
      "추가 작업 필요 시 범위/우선순위를 재지정했는가?",
    ],
  },
  COMPOUND: {
    label: "자산화",
    owner: "Chief Integration",
    ceoAction: "결과를 표준 자산으로 축적하고 다음 사이클 입력으로 연결합니다.",
    checklist: [
      "재사용 가능한 산출물(가이드/템플릿)이 남았는가?",
      "반복 방지 액션이 정의됐는가?",
      "다음 directive 입력으로 연결할 포인트가 있는가?",
    ],
  },
};

export function buildStageDirectiveTemplate(
  stage: ExecutionStage,
  context?: { workId?: string; title?: string; status?: string },
) {
  const workRef = context?.workId?.trim() || "new-work";
  const title = context?.title?.trim() || "우선순위 업무";
  const status = context?.status?.trim() || "unknown";

  if (stage === "PLAN") {
    return `[PLAN] ${title}
- workId: ${workRef}
- 현재상태: ${status}
- 수정 대상 파일 경로(예상): web/src/... , mcp-server/src/...
- 테스트/검증 명령(예상): npm -C web run -s typecheck, cargo test -q -p mcp-server
- 목표/범위/비범위를 확정하고 DoD 3개를 명시해줘.
- 리스크(low/high)와 승인 필요 조건을 함께 보고해줘.`;
  }

  if (stage === "WORK") {
    return `[WORK] ${title}
- workId: ${workRef}
- 수정 대상 파일 경로(필수): <path1>, <path2>
- 테스트/검증 명령(필수): <command1>, <command2>
- 실제 구현/수정 작업을 진행하고 변경 파일 목록을 보고해줘.
- 실행한 검증 명령과 결과를 증빙으로 남겨줘.
- 차단 이슈가 있으면 원인/대안/요청사항을 명확히 보고해줘.`;
  }

  if (stage === "REVIEW") {
    return `[REVIEW] ${title}
- workId: ${workRef}
- 검토 대상 수정 파일 경로(필수): <path1>, <path2>
- 재검증 명령(필수): <command1>, <command2>
- 변경 결과를 품질/회귀/리스크 관점으로 검토해줘.
- 승인 가능 여부와 필요한 추가작업을 분리해서 보고해줘.
- 승인 시 COMPOUND에 남길 표준 자산 항목을 제안해줘.`;
  }

  return `[COMPOUND] ${title}
- workId: ${workRef}
- 후속 WORK 수정 대상 파일 경로(필수): <path1>, <path2>
- 후속 WORK 테스트/검증 명령(필수): <command1>, <command2>
- 이번 사이클의 핵심 결과를 재사용 가능한 가이드로 정리해줘.
- 반복 방지 액션 1개와 다음 사이클 입력 1개를 제안해줘.`;
}
