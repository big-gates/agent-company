import type { RuntimeEvent } from "@/features/runtime-control/model/runtime-types";
import {
  type ExecutionStage,
  type StageTransition,
  extractTransitionKeyFromReason,
  hasRequiredTransitionEventFields,
  inferDefaultTransition,
  parseTransitionKey,
  resolveTransitionFromEventFields,
} from "@/features/runtime-control/model/runtime-stage";

export type StageInboxLevel = "critical" | "attention" | "info";

export type StageInboxItem = {
  id: string;
  stage: ExecutionStage | "BLOCKED";
  level: StageInboxLevel;
  workId: string;
  title: string;
  reason: string;
  rawReason?: string;
  source?: string;
  updatedAt: string;
  fromStage?: string;
  toStage?: string;
  transitionKey?: string;
  requiresUserApproval?: boolean;
  hasRequiredStructuredFields?: boolean;
};

type BlockedReasonCode =
  | "structured-fields-missing"
  | "lead-handoff-invalid"
  | "verification-command-missing"
  | "verification-target-files-empty"
  | "verification-rust-config-missing"
  | "verification-node-config-missing"
  | "verification-node-scripts-missing"
  | "verification-python-config-missing"
  | "work-source-missing"
  | "template-path-forbidden"
  | "git-state-unavailable"
  | "approval-user-final"
  | "approval-transition"
  | "approval-followup-directive"
  | "policy-reapproval"
  | "policy-context-unavailable"
  | "approval-matrix-unavailable"
  | "agent-routing-missing"
  | "cli-timeout"
  | "cli-cancelled"
  | "cli-nonzero"
  | "cli-provider-missing"
  | "cli-spawn-failed"
  | "generic";

type BlockedGuide = {
  typeLabel: string;
  headline: string;
  businessCause: string;
  reasonSummary: string;
  actions: string[];
  directiveTemplate: string;
};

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

function normalizeBlockedEventSource(source?: string): string | null {
  if (!source) {
    return null;
  }

  const normalized = source
    .trim()
    .replace(/([a-z0-9])([A-Z])/g, "$1-$2")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/-+/g, "-")
    .replace(/^-+|-+$/g, "");
  return normalized || null;
}

function parseApprovalFlag(value: unknown): boolean | null {
  if (typeof value === "boolean") {
    return value;
  }

  if (typeof value === "number") {
    if (value === 1) {
      return true;
    }
    if (value === 0) {
      return false;
    }
    return null;
  }

  if (typeof value !== "string") {
    return null;
  }

  const normalized = value.trim().toLowerCase();
  if (!normalized) {
    return null;
  }

  if (
    normalized === "true" ||
    normalized === "1" ||
    normalized === "yes" ||
    normalized === "y" ||
    normalized === "on" ||
    normalized === "t"
  ) {
    return true;
  }
  if (
    normalized === "false" ||
    normalized === "0" ||
    normalized === "no" ||
    normalized === "n" ||
    normalized === "off" ||
    normalized === "f"
  ) {
    return false;
  }

  return null;
}

function isUserApprovalBlockedSource(source?: string): boolean {
  const normalizedSource = normalizeBlockedEventSource(source);
  if (!normalizedSource) {
    return false;
  }

  return /^approval-gate-user(?:-final(?:-approval)?)?$/.test(normalizedSource);
}

function readRequiresUserApprovalRaw(event: RuntimeEvent): unknown {
  if (event.requiresUserApproval !== undefined) {
    return event.requiresUserApproval;
  }

  return (event as RuntimeEvent & { requires_user_approval?: unknown })
    .requires_user_approval;
}

export function resolveInboxTransition(item: StageInboxItem): StageTransition | null {
  const structuredTransition = resolveTransitionFromEventFields(item);
  const isBlockedStructuredTransitionTrusted =
    item.stage !== "BLOCKED" || item.hasRequiredStructuredFields === true;
  if (
    structuredTransition &&
    isBlockedStructuredTransitionTrusted &&
    hasRequiredTransitionEventFields(item, {
      requireApprovalFlag: item.stage === "BLOCKED",
    })
  ) {
    return structuredTransition;
  }

  if (item.stage !== "BLOCKED") {
    return inferDefaultTransition(item.stage);
  }

  return null;
}

function inferBlockedTransitionFromSource(source?: string): StageTransition | null {
  const normalizedSource = normalizeBlockedEventSource(source);
  if (!normalizedSource) {
    return null;
  }

  if (/^approval-gate-(user|follow-?up)$/.test(normalizedSource)) {
    return parseTransitionKey("COMPOUND->CYCLE_END");
  }

  if (/^policy-re-?approval$/.test(normalizedSource)) {
    return parseTransitionKey("PLAN->WORK");
  }

  return null;
}

export function resolveBlockedTransition(event: RuntimeEvent): StageTransition | null {
  const structuredTransition = resolveTransitionFromEventFields(event);
  const hasCompleteStructuredFields =
    structuredTransition &&
    hasRequiredTransitionEventFields(event, { requireApprovalFlag: true });
  if (
    structuredTransition &&
    hasCompleteStructuredFields
  ) {
    return structuredTransition;
  }

  const reasonTransitionKey = extractTransitionKeyFromReason(event.message);
  if (reasonTransitionKey) {
    const parsed = parseTransitionKey(reasonTransitionKey);
    if (parsed) {
      return parsed;
    }
  }

  const inferredFromSource = inferBlockedTransitionFromSource(event.source);
  if (inferredFromSource) {
    return inferredFromSource;
  }

  return null;
}

export function resolveBlockedRequiresUserApproval(
  event: RuntimeEvent,
  blockedTransition: StageTransition | null,
): boolean {
  const explicitFlag = parseApprovalFlag(readRequiresUserApprovalRaw(event));
  if (explicitFlag !== null) {
    return explicitFlag;
  }
  if (blockedTransition?.transitionKey === "COMPOUND->CYCLE_END") {
    return true;
  }
  if (isUserApprovalBlockedSource(event.source)) {
    return true;
  }
  const normalizedMessage = event.message.toLowerCase();
  return normalizedMessage.includes("user final approval") || normalizedMessage.includes("사용자 최종 승인");
}

export function isApprovalGateBlockedItem(item: StageInboxItem): boolean {
  if (item.stage !== "BLOCKED") {
    return false;
  }
  if (item.requiresUserApproval === false) {
    return !!(item.transitionKey || (item.fromStage && item.toStage));
  }
  if (item.requiresUserApproval) {
    return true;
  }
  if (item.transitionKey || (item.fromStage && item.toStage)) {
    return true;
  }

  const normalizedReason = item.reason.trim().toLowerCase();
  return normalizedReason.includes("approval") || normalizedReason.includes("승인");
}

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

function buildBlockedDirectiveTemplate(
  header: string,
  workTitle: string,
  item: StageInboxItem,
  transitionLabel: string,
  reasonSummary: string,
  lines: string[],
) {
  return `[${header}] ${workTitle}
- workId: ${item.workId}
- 차단 전환: ${transitionLabel}
- 차단 사유: ${reasonSummary}
${lines.map((line) => `- ${line}`).join("\n")}`;
}

function classifyBlockedReason(item: StageInboxItem): BlockedReasonCode {
  if (item.hasRequiredStructuredFields === false && isApprovalGateBlockedItem(item)) {
    return "structured-fields-missing";
  }

  const normalizedReason = (item.rawReason?.trim() || item.reason.trim()).toLowerCase();
  const normalizedSource = normalizeBlockedEventSource(item.source);
  if (
    normalizedSource === "directive-structured-fields" ||
    normalizedReason.includes("failurekind=directivefieldmissing")
  ) {
    return "structured-fields-missing";
  }
  if (normalizedReason.includes("failurekind=leadhandoffinvalid")) {
    return "lead-handoff-invalid";
  }
  if (normalizedReason.includes("failurekind=verificationcommandmissing")) {
    if (normalizedReason.includes("targetfilesempty")) {
      return "verification-target-files-empty";
    }
    if (normalizedReason.includes("rustcargotomlmissing")) {
      return "verification-rust-config-missing";
    }
    if (
      normalizedReason.includes("nodepackagejsonmissing") ||
      normalizedReason.includes("nodepackagejsonparseerror")
    ) {
      return "verification-node-config-missing";
    }
    if (normalizedReason.includes("nodescriptsmissing")) {
      return "verification-node-scripts-missing";
    }
    if (normalizedReason.includes("pythonconfigmissing")) {
      return "verification-python-config-missing";
    }
    return "verification-command-missing";
  }

  if (normalizedSource === "approval-gate-user") {
    return "approval-user-final";
  }
  if (normalizedSource === "approval-gate-followup") {
    return "approval-followup-directive";
  }
  if (normalizedSource === "approval-gate") {
    return "approval-transition";
  }
  if (normalizedSource === "policy-reapproval") {
    return "policy-reapproval";
  }
  if (normalizedSource === "policy-context") {
    return "policy-context-unavailable";
  }
  if (normalizedSource === "approval-matrix") {
    return "approval-matrix-unavailable";
  }
  if (normalizedSource === "agent-routing") {
    return "agent-routing-missing";
  }
  if (normalizedSource === "auto-cli") {
    if (normalizedReason.includes("실행 시간 초과") || normalizedReason.includes("timeout")) {
      return "cli-timeout";
    }
    if (normalizedReason.includes("실행 취소") || normalizedReason.includes("cancel")) {
      return "cli-cancelled";
    }
    if (
      normalizedReason.includes("non-zero exit") ||
      normalizedReason.includes("exit status") ||
      normalizedReason.includes("exit code")
    ) {
      return "cli-nonzero";
    }
    if (
      normalizedReason.includes("cli가 설치되어 있지 않습니다") ||
      normalizedReason.includes("cli not installed")
    ) {
      return "cli-provider-missing";
    }
    if (normalizedReason.includes("실행 실패") || normalizedReason.includes("spawn")) {
      return "cli-spawn-failed";
    }
  }

  if (
    normalizedReason.includes("policy context unavailable") ||
    normalizedReason.includes("policy context read error")
  ) {
    return "policy-context-unavailable";
  }
  if (
    normalizedReason.includes("approval matrix unavailable") ||
    normalizedReason.includes("approval rules read error")
  ) {
    return "approval-matrix-unavailable";
  }
  if (
    normalizedReason.includes("policy hash changed") ||
    normalizedReason.includes("must be re-approved")
  ) {
    return "policy-reapproval";
  }
  if (
    normalizedReason.includes("split backlog follow-up directive required") ||
    normalizedReason.includes("follow-up directive")
  ) {
    return "approval-followup-directive";
  }
  if (
    normalizedReason.includes("user final approval required") ||
    normalizedReason.includes("사용자 최종 승인")
  ) {
    return "approval-user-final";
  }
  if (
    normalizedReason.includes("approval required for transition") ||
    normalizedReason.includes("validate approval first")
  ) {
    return "approval-transition";
  }
  if (
    normalizedReason.includes("no registered agents found") ||
    normalizedReason.includes("에이전트가 없습니다")
  ) {
    return "agent-routing-missing";
  }
  if (
    normalizedReason.includes("유효한 work 소스 변경이 감지되지 않았습니다") ||
    normalizedReason.includes("work 소스 변경") ||
    normalizedReason.includes("work source change") ||
    normalizedReason.includes("no valid work source")
  ) {
    return "work-source-missing";
  }
  if (
    normalizedReason.includes("루트 템플릿 경로") ||
    normalizedReason.includes("template path") ||
    normalizedReason.includes("knowledge-base/") ||
    normalizedReason.includes("rag-agent-core/")
  ) {
    return "template-path-forbidden";
  }
  if (
    normalizedReason.includes("git 상태") ||
    normalizedReason.includes("git 실행 전 상태를 읽지 못") ||
    normalizedReason.includes("git 실행 후 상태를 읽지 못") ||
    normalizedReason.includes("repository")
  ) {
    return "git-state-unavailable";
  }
  if (item.requiresUserApproval) {
    return "approval-user-final";
  }
  if (normalizedReason.includes("실행 시간 초과") || normalizedReason.includes("timeout")) {
    return "cli-timeout";
  }
  if (normalizedReason.includes("실행 취소") || normalizedReason.includes("cancel")) {
    return "cli-cancelled";
  }
  if (
    normalizedReason.includes("non-zero exit") ||
    normalizedReason.includes("exit status") ||
    normalizedReason.includes("exit code")
  ) {
    return "cli-nonzero";
  }

  return "generic";
}

export function buildBlockedGuide(item: StageInboxItem): BlockedGuide {
  const rawReason = item.rawReason?.trim() || item.reason.trim();
  const reasonSummary = rawReason || "차단 원인 메시지가 전달되지 않았습니다.";
  const reasonCode = classifyBlockedReason(item);
  const transitionLabel =
    item.fromStage && item.toStage ? `${item.fromStage} -> ${item.toStage}` : "BLOCKED";
  const workTitle = item.title?.trim() || item.workId;

  if (reasonCode === "structured-fields-missing") {
    return {
      typeLabel: "승인 이벤트 필드 누락",
      headline: "승인 전환 필드가 누락되어 오작동 방지 잠금이 걸렸습니다.",
      businessCause:
        "approval 이벤트의 필수 필드가 비어 있어, 잘못된 승인 진행을 막기 위해 시스템이 대기 상태로 전환했습니다.",
      reasonSummary,
      actions: [
        "transitionKey/fromStage/toStage/requiresUserApproval 필드가 모두 채워진 새 BLOCKED 이벤트를 다시 생성합니다.",
        "대시보드 카드에서 전환 정보가 정상 표시되는지 확인합니다.",
        "필드 보강 후 승인 검증을 다시 실행합니다.",
      ],
      directiveTemplate: buildBlockedDirectiveTemplate(
        "STRUCTURED 필드 보강 요청",
        workTitle,
        item,
        transitionLabel,
        reasonSummary,
        [
          "누락 없이 전달할 필드: transitionKey, fromStage, toStage, requiresUserApproval",
          "필드 보강 이벤트 생성 후 승인 재검증을 실행해줘.",
        ],
      ),
    };
  }

  if (reasonCode === "lead-handoff-invalid") {
    return {
      typeLabel: "핸드오프 포맷 오류",
      headline: "산출물 포맷이 표준과 달라 worker 실행이 차단됐습니다.",
      businessCause:
        "worker 파싱 안정성을 위해 산출물 3종(work-breakdown/worker-handoff/verification-plan)에 필수 섹션/표가 없으면 WORK가 중단됩니다.",
      reasonSummary,
      actions: [
        "work-breakdown.md: Scope Matrix, File Lock Strategy 섹션을 채웁니다.",
        "worker-handoff.md: Delegation Matrix, Escalation Rules 섹션을 채웁니다.",
        "verification-plan.md: Command Matrix, Failure Handling 섹션을 채웁니다.",
      ],
      directiveTemplate: buildBlockedDirectiveTemplate(
        "핸드오프 문서 보강",
        workTitle,
        item,
        transitionLabel,
        reasonSummary,
        [
          "outputDir의 work-breakdown/worker-handoff/verification-plan 3개 문서를 표준 포맷으로 보강",
          "각 문서의 필수 섹션/표 헤더를 포함",
          "보강 후 WORK 재실행",
        ],
      ),
    };
  }

  if (reasonCode === "verification-command-missing") {
    return {
      typeLabel: "검증 명령 추론 실패",
      headline: "실행 가능한 검증 명령을 찾지 못해 WORK가 차단됐습니다.",
      businessCause:
        "targetFiles와 프로젝트 설정(Cargo.toml/package.json/pytest 설정) 기반으로 검증 명령을 만들지 못하면 품질 게이트를 통과할 수 없습니다.",
      reasonSummary,
      actions: [
        "directive의 verificationCommands를 직접 명시합니다.",
        "targetFiles 경로와 언어별 설정 파일 존재 여부를 확인합니다.",
        "명령을 수동 실행해 통과를 확인한 뒤 재시도합니다.",
      ],
      directiveTemplate: buildBlockedDirectiveTemplate(
        "검증 명령 수동 지정",
        workTitle,
        item,
        transitionLabel,
        reasonSummary,
        [
          "verificationCommands(필수): <command1>, <command2>",
          "targetFiles(필수): <path1>, <path2>",
          "명령 실행 결과 첨부 후 WORK 재실행",
        ],
      ),
    };
  }

  if (reasonCode === "verification-target-files-empty") {
    return {
      typeLabel: "targetFiles 누락",
      headline: "검증 명령 추론에 필요한 targetFiles가 비어 있습니다.",
      businessCause:
        "targetFiles가 없으면 스코프 기반 검증 명령을 만들 수 없어 WORK 단계가 차단됩니다.",
      reasonSummary,
      actions: [
        "수정 대상 파일 경로를 targetFiles에 반드시 입력합니다.",
        "glob 대신 실제 경로 기준으로 작성합니다.",
        "verificationCommands도 함께 명시해 재시도합니다.",
      ],
      directiveTemplate: buildBlockedDirectiveTemplate(
        "targetFiles/검증 명령 보강",
        workTitle,
        item,
        transitionLabel,
        reasonSummary,
        [
          "targetFiles(필수): <path1>, <path2>",
          "verificationCommands(필수): <command1>, <command2>",
          "보강 후 WORK 재실행",
        ],
      ),
    };
  }

  if (reasonCode === "verification-rust-config-missing") {
    return {
      typeLabel: "Rust 검증 설정 누락",
      headline: "Rust 파일이 감지됐지만 Cargo.toml을 찾지 못했습니다.",
      businessCause:
        "Rust 타겟 변경 시 Cargo.toml 기반 검증 명령이 필요하며, 설정 파일 부재 시 자동 검증이 불가능합니다.",
      reasonSummary,
      actions: [
        "작업 루트 또는 타겟 상위 경로에 Cargo.toml 존재 여부를 확인합니다.",
        "필요 시 verificationCommands에 `cargo test ...`를 직접 지정합니다.",
        "경로/명령 수정 후 재실행합니다.",
      ],
      directiveTemplate: buildBlockedDirectiveTemplate(
        "Rust 검증 경로 정정",
        workTitle,
        item,
        transitionLabel,
        reasonSummary,
        [
          "Rust targetFiles 경로와 Cargo.toml 위치 점검",
          "verificationCommands에 cargo test 명령 수동 지정",
          "재실행 후 결과 보고",
        ],
      ),
    };
  }

  if (reasonCode === "verification-node-config-missing" || reasonCode === "verification-node-scripts-missing") {
    return {
      typeLabel: "Node 검증 설정 누락",
      headline: "Node 검증 스크립트를 찾지 못해 WORK가 차단됐습니다.",
      businessCause:
        "package.json 또는 scripts(typecheck/check/test)가 없으면 자동 검증 명령을 구성할 수 없습니다.",
      reasonSummary,
      actions: [
        "타겟 경로 상위의 package.json 존재 여부를 확인합니다.",
        "scripts에 typecheck/check/test 중 하나를 정의합니다.",
        "verificationCommands를 수동 지정해 즉시 실행합니다.",
      ],
      directiveTemplate: buildBlockedDirectiveTemplate(
        "Node 검증 스크립트 보강",
        workTitle,
        item,
        transitionLabel,
        reasonSummary,
        [
          "package.json scripts(typecheck/check/test) 점검",
          "verificationCommands 수동 지정",
          "명령 실행 결과 포함해 WORK 재실행",
        ],
      ),
    };
  }

  if (reasonCode === "verification-python-config-missing") {
    return {
      typeLabel: "Python 검증 설정 누락",
      headline: "Python 검증 설정을 찾지 못해 WORK가 차단됐습니다.",
      businessCause:
        "pyproject.toml/pytest.ini 등 pytest 실행 근거가 없으면 자동 검증 명령을 안전하게 만들 수 없습니다.",
      reasonSummary,
      actions: [
        "pyproject.toml 또는 pytest 설정 파일 존재 여부를 확인합니다.",
        "verificationCommands에 pytest 명령을 수동 지정합니다.",
        "명령 실행 결과를 첨부해 재실행합니다.",
      ],
      directiveTemplate: buildBlockedDirectiveTemplate(
        "Python 검증 명령 지정",
        workTitle,
        item,
        transitionLabel,
        reasonSummary,
        [
          "pytest 설정 파일 위치 확인",
          "verificationCommands에 python -m pytest ... 지정",
          "실행 결과 첨부 후 WORK 재실행",
        ],
      ),
    };
  }

  if (reasonCode === "work-source-missing") {
    return {
      typeLabel: "WORK 변경 증빙 부족",
      headline: "실제 소스 변경 증빙이 부족해 WORK 완료가 반려됐습니다.",
      businessCause:
        "출력 로그만 있고 프로젝트 소스 변경이 확인되지 않으면 품질 게이트가 다음 단계 진행을 차단합니다.",
      reasonSummary,
      actions: [
        "이번 실행에서 수정한 실제 소스 파일 경로를 명시합니다.",
        "변경 목적과 검증 결과를 함께 첨부합니다.",
        "증빙을 포함해 동일 workId로 재승인 요청합니다.",
      ],
      directiveTemplate: buildBlockedDirectiveTemplate(
        "WORK 증빙 보강 후 재승인",
        workTitle,
        item,
        transitionLabel,
        reasonSummary,
        [
          "실제 소스 변경 파일(필수): <path1>, <path2>",
          "파일별 변경 목적(필수): <path1 purpose>, <path2 purpose>",
          "검증 명령/결과(필수): <command1>, <command2>",
          `${transitionLabel} 승인 재요청`,
        ],
      ),
    };
  }

  if (reasonCode === "template-path-forbidden") {
    return {
      typeLabel: "금지 경로 수정 시도",
      headline: "런타임 금지 템플릿 경로를 수정해 작업이 차단됐습니다.",
      businessCause:
        "root 템플릿(`knowledge-base/`, `rag-agent-core/`) 직접 수정은 운영 정책상 차단되며 outputDir/.agentCompany 경로를 사용해야 합니다.",
      reasonSummary,
      actions: [
        "수정 대상을 workdir 내 허용 경로로 재지정합니다.",
        "템플릿 변경이 필요하면 .agentCompany 경로 기반으로 지시를 바꿉니다.",
        "허용 경로 목록 확인 후 WORK를 재실행합니다.",
      ],
      directiveTemplate: buildBlockedDirectiveTemplate(
        "경로 정책 맞춤 재실행",
        workTitle,
        item,
        transitionLabel,
        reasonSummary,
        [
          "금지 경로(knowledge-base/, rag-agent-core/) 직접 수정 금지",
          "허용 경로(필수): <path1>, <path2>",
          "경로 정정 후 WORK 재실행 및 결과 보고",
        ],
      ),
    };
  }

  if (reasonCode === "git-state-unavailable") {
    return {
      typeLabel: "Git 상태 판독 실패",
      headline: "git 상태를 읽지 못해 소스 변경 검증이 중단됐습니다.",
      businessCause:
        "WORK 품질 게이트는 git 상태 비교를 사용하므로, 저장소 상태 확인 실패 시 안전하게 차단됩니다.",
      reasonSummary,
      actions: [
        "현재 저장소 경로와 브랜치 상태를 확인합니다.",
        "동시에 실행 중인 작업 수를 줄여 단일 작업으로 재시도합니다.",
        "기준 커밋/변경 파일/검증 로그를 포함해 다시 보고받습니다.",
      ],
      directiveTemplate: buildBlockedDirectiveTemplate(
        "Git 상태 복구 후 재검증",
        workTitle,
        item,
        transitionLabel,
        reasonSummary,
        [
          "현재 브랜치/HEAD 커밋/변경 파일 목록을 보고해줘.",
          "WORK 검증 명령 재실행 결과를 첨부해줘.",
          `${transitionLabel} 재승인 요청`,
        ],
      ),
    };
  }

  if (reasonCode === "approval-user-final") {
    return {
      typeLabel: "사용자 최종 승인 대기",
      headline: "최종 사용자 승인 단계라 자동으로 다음 단계로 넘어가지 않았습니다.",
      businessCause:
        "정책상 `COMPOUND -> CYCLE_END`는 사용자 확인이 필수라 자동 승인 없이 대기합니다.",
      reasonSummary,
      actions: [
        "산출물/리스크 요약을 확인합니다.",
        "문제 없으면 승인 버튼으로 최종 승인합니다.",
        "보완 필요 시 아래 템플릿으로 추가 작업을 지시합니다.",
      ],
      directiveTemplate: buildBlockedDirectiveTemplate(
        "최종 승인 전 보완 요청",
        workTitle,
        item,
        transitionLabel,
        reasonSummary,
        [
          "최종 승인 전 보완 필요 항목 3가지를 우선순위로 정리해줘.",
          "각 항목의 수정 파일 경로와 검증 명령을 포함해줘.",
          "보완 완료 후 REVIEW 재검증 보고",
        ],
      ),
    };
  }

  if (reasonCode === "approval-transition") {
    return {
      typeLabel: "전환 승인 미완료",
      headline: "단계 전환 승인이 없어 실행이 대기 중입니다.",
      businessCause:
        "운영 모드 전결 매트릭스에서 요구하는 승인 이벤트가 아직 기록되지 않아 다음 단계 진입이 막혔습니다.",
      reasonSummary,
      actions: [
        "현재 전환(from/to)과 승인 주체(orgLevel)를 확인합니다.",
        "승인 가능 주체로 승인 이벤트를 먼저 생성합니다.",
        "승인 기록 생성 후 자동 루프를 재개합니다.",
      ],
      directiveTemplate: buildBlockedDirectiveTemplate(
        "전환 승인 이벤트 생성 요청",
        workTitle,
        item,
        transitionLabel,
        reasonSummary,
        [
          "현재 전환에 필요한 approver orgLevel 확인",
          "승인 이벤트 생성 후 상태 스냅샷 재보고",
          "승인 반려 시 반려 사유와 대체 approver 제시",
        ],
      ),
    };
  }

  if (reasonCode === "approval-followup-directive") {
    return {
      typeLabel: "후속 Directive 미등록",
      headline: "사이클 종료 전에 필요한 후속 directive가 아직 등록되지 않았습니다.",
      businessCause:
        "split backlog 가드가 활성화된 작업은 후속 작업 directive 등록이 완료돼야 `CYCLE_END`로 진행됩니다.",
      reasonSummary,
      actions: [
        "BLOCKED 메시지의 marker/hint를 기준으로 후속 directive를 등록합니다.",
        "후속 directive가 기록됐는지 확인합니다.",
        "등록 완료 후 승인 단계를 다시 진행합니다.",
      ],
      directiveTemplate: buildBlockedDirectiveTemplate(
        "후속 Directive 등록",
        workTitle,
        item,
        transitionLabel,
        reasonSummary,
        [
          "split backlog 후속 directive를 marker 형식에 맞춰 등록해줘.",
          "등록된 directiveId와 핵심 목표를 보고해줘.",
          "등록 확인 후 CYCLE_END 승인 재시도",
        ],
      ),
    };
  }

  if (reasonCode === "policy-reapproval") {
    return {
      typeLabel: "정책 변경 재승인 필요",
      headline: "정책 해시가 바뀌어 기존 승인이 무효화되었습니다.",
      businessCause:
        "운영 정책 변경 시 이전 승인 기록으로는 진행할 수 없어, 동일 전환에 대해 재승인이 필요합니다.",
      reasonSummary,
      actions: [
        "변경된 정책 기준으로 위험도/범위를 재확인합니다.",
        "PLAN -> WORK 전환 승인을 다시 생성합니다.",
        "재승인 완료 후 실행을 재개합니다.",
      ],
      directiveTemplate: buildBlockedDirectiveTemplate(
        "정책 변경 재승인 요청",
        workTitle,
        item,
        transitionLabel,
        reasonSummary,
        [
          "정책 변경 영향 요약(범위/리스크) 보고",
          "PLAN->WORK 재승인 이벤트 생성",
          "재승인 완료 후 실행 재개",
        ],
      ),
    };
  }

  if (reasonCode === "policy-context-unavailable") {
    return {
      typeLabel: "정책 컨텍스트 읽기 실패",
      headline: "정책 컨텍스트를 읽지 못해 안전 모드로 차단되었습니다.",
      businessCause:
        "운영 정책/환경 컨텍스트가 없으면 승인 규칙을 계산할 수 없어 시스템이 보호 모드로 멈춥니다.",
      reasonSummary,
      actions: [
        "workdir의 `.agentCompany/AGENTS.md` 및 정책 파일 접근성을 확인합니다.",
        "권한/경로 문제를 해결한 뒤 런타임을 재시작합니다.",
        "재시작 후 BLOCKED 해제 여부를 확인합니다.",
      ],
      directiveTemplate: buildBlockedDirectiveTemplate(
        "정책 컨텍스트 복구 점검",
        workTitle,
        item,
        transitionLabel,
        reasonSummary,
        [
          "정책 파일 경로/권한/파싱 가능 여부 점검",
          "복구 후 런타임 재시작 및 상태 보고",
          "BLOCKED 해제 확인 로그 첨부",
        ],
      ),
    };
  }

  if (reasonCode === "approval-matrix-unavailable") {
    return {
      typeLabel: "전결 매트릭스 로딩 실패",
      headline: "승인 매트릭스를 읽지 못해 단계 전환 검증이 중단됐습니다.",
      businessCause:
        "전결 표를 읽지 못하면 누가 승인 가능한지 판단할 수 없어 자동 진행이 차단됩니다.",
      reasonSummary,
      actions: [
        "AGENTS.md 전결 매트릭스 섹션 형식이 유지되는지 확인합니다.",
        "파싱 오류 수정 후 런타임을 재시작합니다.",
        "승인 규칙 로딩 성공 로그를 확인합니다.",
      ],
      directiveTemplate: buildBlockedDirectiveTemplate(
        "승인 매트릭스 복구",
        workTitle,
        item,
        transitionLabel,
        reasonSummary,
        [
          "AGENTS.md 전결 매트릭스 파싱 오류 점검/수정",
          "복구 후 runtime status 재확인",
          "승인 규칙 로딩 성공 증빙 첨부",
        ],
      ),
    };
  }

  if (reasonCode === "agent-routing-missing") {
    return {
      typeLabel: "에이전트 라우팅 대상 없음",
      headline: "현재 workdir에 등록된 에이전트가 없어 작업을 배정할 수 없습니다.",
      businessCause:
        "실행 단계별 담당 에이전트가 비어 있으면 런타임은 작업 분배를 할 수 없어 BLOCKED 처리합니다.",
      reasonSummary,
      actions: [
        "현재 workdir에 orchestrator/worker 에이전트를 최소 1명 이상 등록합니다.",
        "필요 역할이 누락됐는지 org 차트를 확인합니다.",
        "등록 후 동일 작업을 재실행합니다.",
      ],
      directiveTemplate: buildBlockedDirectiveTemplate(
        "에이전트 등록 후 재실행",
        workTitle,
        item,
        transitionLabel,
        reasonSummary,
        [
          "workdir 대상 에이전트 등록(최소 orchestrator 1명)",
          "역할별 라우팅 가능 여부 확인",
          "등록 완료 후 WORK 재실행",
        ],
      ),
    };
  }

  if (reasonCode === "cli-timeout") {
    return {
      typeLabel: "자동 실행 타임아웃",
      headline: "자동 실행 시간이 제한을 넘어 프로세스가 중단됐습니다.",
      businessCause:
        "장시간 실행/루프/대형 인덱싱 등으로 timeoutMs를 초과하면 시스템이 강제 종료해 BLOCKED 됩니다.",
      reasonSummary,
      actions: [
        "이번 작업 범위를 쪼개어 지시합니다.",
        "필요하면 timeout 설정을 조정합니다.",
        "재실행 시 중간 산출물을 남기도록 지시합니다.",
      ],
      directiveTemplate: buildBlockedDirectiveTemplate(
        "타임아웃 회피 재실행",
        workTitle,
        item,
        transitionLabel,
        reasonSummary,
        [
          "작업을 2~3개 하위 단계로 분할",
          "각 단계 종료 기준과 검증 명령 명시",
          "단계별 완료 보고 후 다음 단계 진행",
        ],
      ),
    };
  }

  if (reasonCode === "cli-cancelled") {
    return {
      typeLabel: "자동 실행 취소",
      headline: "실행이 수동/시스템 취소되어 현재 단계가 중단됐습니다.",
      businessCause:
        "취소 이벤트가 발생하면 실행 결과 무결성이 보장되지 않아 BLOCKED 상태로 안전 정지됩니다.",
      reasonSummary,
      actions: [
        "취소 원인(사용자/시스템)을 확인합니다.",
        "중간 산출물의 유효성을 검토합니다.",
        "필요 시 동일 범위로 재실행합니다.",
      ],
      directiveTemplate: buildBlockedDirectiveTemplate(
        "취소 후 재실행",
        workTitle,
        item,
        transitionLabel,
        reasonSummary,
        [
          "취소 원인과 영향 범위 보고",
          "중간 산출물 재사용 가능 여부 판단",
          "재실행 계획(범위/검증) 제시",
        ],
      ),
    };
  }

  if (reasonCode === "cli-nonzero") {
    return {
      typeLabel: "명령 비정상 종료",
      headline: "자동 실행 명령이 non-zero exit로 실패했습니다.",
      businessCause:
        "실행 커맨드가 에러 종료되면 결과 신뢰성을 보장할 수 없어 승인 단계로 넘어가지 않습니다.",
      reasonSummary,
      actions: [
        "실패한 명령과 종료 코드(exit code)를 확인합니다.",
        "실패 원인을 수정한 뒤 동일 검증 명령을 재실행합니다.",
        "성공 로그를 첨부해 재승인 요청합니다.",
      ],
      directiveTemplate: buildBlockedDirectiveTemplate(
        "명령 실패 원인 수정",
        workTitle,
        item,
        transitionLabel,
        reasonSummary,
        [
          "실패 명령/exit code/오류 로그 요약",
          "수정 대상 파일 및 조치 내용 정리",
          "재검증 성공 로그 첨부 후 재승인 요청",
        ],
      ),
    };
  }

  if (reasonCode === "cli-provider-missing") {
    return {
      typeLabel: "Provider CLI 미설치",
      headline: "필수 AI CLI가 설치되지 않아 자동 실행이 시작되지 않았습니다.",
      businessCause:
        "에이전트 타입에 필요한 실행 바이너리가 없으면 WORK/REVIEW 자동 실행 자체가 불가능합니다.",
      reasonSummary,
      actions: [
        "해당 provider CLI 설치 여부를 확인합니다.",
        "설치 후 PATH 인식 상태를 확인합니다.",
        "런타임에서 동일 작업을 재실행합니다.",
      ],
      directiveTemplate: buildBlockedDirectiveTemplate(
        "CLI 설치 후 재실행",
        workTitle,
        item,
        transitionLabel,
        reasonSummary,
        [
          "필수 provider CLI 설치 및 버전 확인",
          "실행 환경 PATH 점검",
          "동일 단계 재실행 후 로그 보고",
        ],
      ),
    };
  }

  if (reasonCode === "cli-spawn-failed") {
    return {
      typeLabel: "프로세스 시작 실패",
      headline: "자동 실행 프로세스 생성 단계에서 실패했습니다.",
      businessCause:
        "OS 리소스/권한/실행 파일 문제로 프로세스를 띄우지 못하면 시스템이 즉시 BLOCKED 처리합니다.",
      reasonSummary,
      actions: [
        "실행 바이너리 권한과 실행 경로를 확인합니다.",
        "동시 실행 수를 낮춰 리소스 여유를 확보합니다.",
        "환경 점검 후 재실행합니다.",
      ],
      directiveTemplate: buildBlockedDirectiveTemplate(
        "프로세스 생성 실패 복구",
        workTitle,
        item,
        transitionLabel,
        reasonSummary,
        [
          "실행 경로/권한/시스템 리소스 점검",
          "동시 실행 수 제한 후 재시도",
          "복구 결과와 재실행 로그 보고",
        ],
      ),
    };
  }

  return {
    typeLabel: "기타 정책/실행 예외",
    headline: "실행 정책 검증 중 예외가 발생해 대기 상태로 전환됐습니다.",
    businessCause:
      "현재 메시지만으로는 특정 유형 판별이 어려워, 원인 요약과 재실행 조건을 명확히 지정해야 빠르게 해제됩니다.",
    reasonSummary,
    actions: [
      "원인 로그를 한 줄로 요약해 공유합니다.",
      "재실행 범위(파일/명령/완료기준)를 다시 지정합니다.",
      "재실행 후 증빙 로그를 첨부해 재승인 요청합니다.",
    ],
    directiveTemplate: buildBlockedDirectiveTemplate(
      "BLOCKED 원인 정리 후 재실행",
      workTitle,
      item,
      transitionLabel,
      reasonSummary,
      [
        "원인 분석 1문장 + 즉시 조치 3가지",
        "수정 파일 경로/검증 명령/완료기준 명시",
        `${transitionLabel} 재승인 요청`,
      ],
    ),
  };
}
