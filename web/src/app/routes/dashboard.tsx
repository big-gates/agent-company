import {
  DndContext,
  DragOverlay,
  type DragEndEvent,
  type DragStartEvent,
  useSensor,
  useSensors,
  PointerSensor,
  MouseSensor,
  TouchSensor,
  defaultDropAnimationSideEffects,
  type DropAnimation,
  closestCorners,
  useDroppable,
  type CollisionDetection,
} from "@dnd-kit/core";
import { Suspense, lazy, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useLoaderData } from "react-router-dom";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import {
  getAgentLayout,
  listAgents,
  saveAgentLayout,
  updateAgent,
} from "@/features/agent-management/api/agents-api";
import { AgentCharacterCard } from "@/features/agent-management/ui/agent-character-card";
import { AgentConnectionMap } from "@/features/agent-management/ui/agent-connection-map";
import { AgentWindow } from "@/features/agent-management/ui/agent-window";
import {
  type ElementSize,
  type WindowPosition,
  useTerminalStore,
} from "@/features/agent-management/store/terminal-store";
import { listCommunicationLogs } from "@/features/communication-log/api/logs-api";
import { listGoalCards } from "@/features/goal-board/api/goals-api";
import {
  getCycleReport,
  getAgentHeatmap,
  getCycleCompletion,
  getDirectiveHistory,
  getExperienceStats,
  getExperienceTimeline,
  getNextDirectiveSuggestion,
  getRuntimeAgentGuidelines,
  getRuntimeOrgChart,
  getRuntimeSettings,
  getRuntimeStatus,
  getRuntimeMetrics,
  previewRuntimeMemberScorePolicy,
  approveRuntimeMemberScorePolicy,
  applyRuntimeMemberScorePolicy,
  rollbackRuntimeMemberScorePolicy,
  getRuntimeScalingPolicy,
  getRuntimeScalingStatus,
  getRuntimeWorktrees,
  recordRuntimeUserApproval,
  reconcileRuntimeScaling,
  deleteRuntimeWorktree,
  saveRuntimeSettings,
  saveRuntimeScalingPolicy,
  draftRuntimeDirective,
  submitRuntimeDirective,
  validateRuntimeApproval,
  getRuntimeWebSocketUrl,
  pauseTask,
  resumeTask,
  retryTask,
  deleteTask,
  pauseRuntime,
  resumeRuntime,
} from "@/features/runtime-control/api/runtime-api";
import type {
  AgentExperienceSummary,
  AgentHeatmap,
  CycleCompletion,
  DirectiveHistory,
  EpisodeDayItem,
  ExperienceStats,
  ExperienceTimeline,
  NextDirectiveSuggestion,
  RuntimeEvent,
  RuntimeExecutionSettings,
  RuntimeDirectiveDraftResponse,
  RuntimeMemberScorePolicyApproveResponse,
  RuntimeMemberScorePolicyPreviewResponse,
  RuntimeMemberScorePolicy,
  RuntimeMemberScorePolicyApplyResponse,
  RuntimeMemberScorePolicyRollbackResponse,
  RuntimeOperatingMode,
  RuntimeRiskLevel,
  RuntimeScalingPolicy,
  RuntimeScalingStatus,
  RuntimeSnapshot,
  RuntimeSocketMessage,
  RuntimeWorktreeItem,
  WorkTask,
} from "@/features/runtime-control/model/runtime-types";
import {
  EXECUTION_STAGES,
  type ExecutionStage,
  type StageTransition,
  assessCodeChangeOnlyTask,
  buildStageProgress,
  extractTransitionKeyFromReason,
  hasRequiredTransitionEventFields,
  inferDefaultTransition,
  isCompletedTaskStatus,
  normalizeExecutionStage,
  parseTransitionKey,
  resolveTransitionFromEventFields,
  resolveStageFromTaskStatus,
} from "@/features/runtime-control/model/runtime-stage";
import { RuntimeLogTerminal } from "@/features/runtime-control/ui/runtime-log-terminal";
import { ReportsHubModal } from "@/features/runtime-control/ui/reports-hub-modal";
import { WorkReportModal } from "@/features/runtime-control/ui/work-report-modal";
import { useRuntimeControlStore } from "@/features/runtime-control/store/runtime-control-store";
import { queryKeys } from "@/shared/api/query-keys";
import { usePageTitle } from "@/shared/ui/hooks/use-page-title";

const MIN_ZOOM = 0.1;
const MAX_ZOOM = 3;
const DEFAULT_AGENT_SIZE: ElementSize = { width: 453, height: 553 };
const CENTER_STACK_OFFSET = 24;
const ACTIVITY_RECENT_MS = 45_000;
const ACTIVITY_HISTORY_LIMIT = 5;
const SCALING_FEED_LIMIT = 18;
const TASK_LIST_INITIAL_VISIBLE_COUNT = 5;

const DEFAULT_SCALING_POLICY: RuntimeScalingPolicy = {
  minMembers: 0,
  maxMembers: 6,
  targetThroughputPerMember: 2,
  evaluationIntervalSec: 60,
  cooldownSec: 600,
};

const DEFAULT_EXECUTION_SETTINGS: RuntimeExecutionSettings = {
  cliTimeoutMs: 3_600_000,
  baseBranch: "main",
  directiveAutoApprove: false,
  codexExtraArgs: "",
  claudeExtraArgs: "",
  geminiExtraArgs: "",
};

const APPROVAL_USER_ID_KEY = "agent-company.approval.user-id";
const APPROVAL_USER_TOKEN_KEY = "agent-company.approval.user-token";
const AUTO_FOLLOW_UP_ENABLED_KEY_PREFIX = "agent-company.auto-follow-up.enabled.";
const REPORT_SEEN_WORK_IDS_KEY_PREFIX = "agent-company.report-seen.work-ids.";

const AgentCreateFormLazy = lazy(async () => {
  const module = await import("@/features/agent-management/ui/agent-create-form");
  return { default: module.AgentCreateForm };
});

const OrganizationPageLazy = lazy(async () => {
  const module = await import("@/features/organization/routes/organization-page");
  return { default: module.OrganizationPage };
});

function clampZoom(value: number) {
  return Math.max(MIN_ZOOM, Math.min(MAX_ZOOM, value));
}

function readLocalStorageValue(key: string, fallback: string) {
  if (typeof window === "undefined") {
    return fallback;
  }

  const loaded = window.localStorage.getItem(key);
  if (!loaded) {
    return fallback;
  }

  const normalized = loaded.trim();
  return normalized || fallback;
}

function saveLocalStorageValue(key: string, value: string) {
  if (typeof window === "undefined") {
    return;
  }

  const normalized = value.trim();
  if (!normalized) {
    window.localStorage.removeItem(key);
    return;
  }

  window.localStorage.setItem(key, normalized);
}

function buildAutoFollowUpEnabledStorageKey(workdir: string) {
  return `${AUTO_FOLLOW_UP_ENABLED_KEY_PREFIX}${workdir}`;
}

function readAutoFollowUpEnabled(workdir: string): boolean {
  const normalizedWorkdir = workdir.trim();
  if (!normalizedWorkdir) {
    return false;
  }

  return (
    readLocalStorageValue(
      buildAutoFollowUpEnabledStorageKey(normalizedWorkdir),
      "false",
    ) === "true"
  );
}

function saveAutoFollowUpEnabled(workdir: string, enabled: boolean) {
  const normalizedWorkdir = workdir.trim();
  if (!normalizedWorkdir) {
    return;
  }

  saveLocalStorageValue(
    buildAutoFollowUpEnabledStorageKey(normalizedWorkdir),
    enabled ? "true" : "",
  );
}

function buildReportSeenWorkIdsStorageKey(workdir: string) {
  return `${REPORT_SEEN_WORK_IDS_KEY_PREFIX}${workdir}`;
}

function dedupeNonEmptyStrings(values: string[]) {
  return Array.from(
    new Set(
      values
        .map((value) => value.trim())
        .filter((value) => value.length > 0),
    ),
  );
}

function splitSimpleDraftItems(raw: string, maxItems = 12) {
  const normalized = raw.trim();
  if (!normalized) {
    return [];
  }
  const tokens = normalized.includes("\n")
    ? normalized.split("\n")
    : normalized.split(/[,;]+/);
  return dedupeNonEmptyStrings(tokens).slice(0, maxItems);
}

function joinSimpleDraftItems(values: string[]) {
  return dedupeNonEmptyStrings(values).join("\n");
}

function memberScorePolicyDistance(a: RuntimeMemberScorePolicy, b: RuntimeMemberScorePolicy) {
  return (
    Math.abs(a.baseImplementationProfileBonus - b.baseImplementationProfileBonus) +
    Math.abs(a.backendMatchBonus - b.backendMatchBonus) +
    Math.abs(a.backendFallbackBonus - b.backendFallbackBonus) +
    Math.abs(a.ragMatchBonus - b.ragMatchBonus) +
    Math.abs(a.ragFallbackBonus - b.ragFallbackBonus) +
    Math.abs(a.frontendMatchBonus - b.frontendMatchBonus) +
    Math.abs(a.frontendFallbackBonus - b.frontendFallbackBonus) +
    Math.abs(a.qualityMatchBonus - b.qualityMatchBonus) +
    Math.abs(a.qualityFallbackBonus - b.qualityFallbackBonus) +
    Math.abs(a.highRiskBonus - b.highRiskBonus)
  );
}

function readSeenReportWorkIds(workdir: string): string[] {
  const normalizedWorkdir = workdir.trim();
  if (!normalizedWorkdir) {
    return [];
  }

  const raw = readLocalStorageValue(
    buildReportSeenWorkIdsStorageKey(normalizedWorkdir),
    "",
  );
  if (!raw) {
    return [];
  }

  try {
    const parsed = JSON.parse(raw) as unknown;
    if (!Array.isArray(parsed)) {
      return [];
    }
    return dedupeNonEmptyStrings(
      parsed.filter((item): item is string => typeof item === "string"),
    );
  } catch {
    return [];
  }
}

function saveSeenReportWorkIds(workdir: string, workIds: string[]) {
  const normalizedWorkdir = workdir.trim();
  if (!normalizedWorkdir) {
    return;
  }

  const deduped = dedupeNonEmptyStrings(workIds);
  if (deduped.length === 0) {
    saveLocalStorageValue(buildReportSeenWorkIdsStorageKey(normalizedWorkdir), "");
    return;
  }

  saveLocalStorageValue(
    buildReportSeenWorkIdsStorageKey(normalizedWorkdir),
    JSON.stringify(deduped),
  );
}

function isRuntimeSocketMessage(value: unknown): value is RuntimeSocketMessage {
  if (!value || typeof value !== "object") {
    return false;
  }

  return "type" in value && typeof value.type === "string";
}

function toAgentActivityEvent(message: Extract<RuntimeSocketMessage, { type: "runtime:agent_stream" }>): RuntimeEvent {
  const stream = message.payload.stream;
  const level =
    stream === "stderr"
      ? "warning"
      : stream === "system"
        ? "info"
        : "info";

  return {
    timestamp: message.payload.timestamp,
    level,
    stage: stream.toUpperCase(),
    agent: message.payload.agent,
    workdir: message.payload.workdir,
    workId: message.payload.requestId,
    operatingMode: "adaptive",
    riskLevel: stream === "stderr" ? "high" : "unknown",
    policyHash: "unknown",
    message: message.payload.content,
    source: "runtime:agent_stream",
  };
}

type AgentExecutionStatus = "busy" | "active" | "idle";

type AgentExecutionSnapshot = {
  agentId: string;
  status: AgentExecutionStatus;
  statusLabel: string;
  statusColor: string;
  headline: string;
  detail: string;
  updatedAgo: string;
  workRef: string;
  history: RuntimeEvent[];
};

type ScalingFeedItem = {
  id: string;
  timestamp: string;
  eventType: string;
  state: string;
  chiefGroupId: string;
  reason: string;
  decisions: string[];
};

type SimpleDirectiveDraftEditable = {
  goal: string;
  targetFilesText: string;
  verificationCommandsText: string;
  nonGoalsText: string;
};

type SimpleDraftChecklist = {
  scopeReviewed: boolean;
  verificationReviewed: boolean;
};

const EMPTY_SIMPLE_DRAFT_CHECKLIST: SimpleDraftChecklist = {
  scopeReviewed: false,
  verificationReviewed: false,
};

type StageInboxLevel = "critical" | "attention" | "info";

type StageInboxItem = {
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

function resolveInboxTransition(item: StageInboxItem): StageTransition | null {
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

function resolveBlockedTransition(event: RuntimeEvent): StageTransition | null {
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

function resolveBlockedRequiresUserApproval(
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

function isApprovalGateBlockedItem(item: StageInboxItem): boolean {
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

const STAGE_GUIDES: Record<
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

function buildStageDirectiveTemplate(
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

function buildBlockedGuide(item: StageInboxItem): BlockedGuide {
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

function toFriendlyActivityStageLabel(stage?: string | null) {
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

function toFriendlyActivityHistoryLabel(event: RuntimeEvent) {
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

function toFriendlyActivityMemo(event?: RuntimeEvent | null) {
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

function toFriendlyOrgLevelLabel(level: string) {
  if (level === "orchestrator") {
    return "총괄";
  }

  if (level === "worker") {
    return "실행";
  }

  return level;
}

function truncateMessage(value: string, max = 78) {
  if (value.length <= max) {
    return value;
  }

  return `${value.slice(0, max - 1)}…`;
}

function formatRelativeTime(timestamp: string, nowMs: number) {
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

function formatScalingDecision(decision: {
  roleType: string;
  action: string;
  delta: number;
}) {
  return `${decision.roleType}:${decision.action}(${decision.delta})`;
}

function toDirectiveDueBy(hours: number) {
  return new Date(Date.now() + hours * 60 * 60 * 1000).toISOString();
}

function buildDirectiveInstructionFromSimpleDraft(
  sourceInstruction: string,
  editable: SimpleDirectiveDraftEditable,
) {
  const lines = [sourceInstruction.trim()];
  const goal = editable.goal.trim();
  const targetFiles = splitSimpleDraftItems(editable.targetFilesText, 8);
  const verificationCommands = splitSimpleDraftItems(
    editable.verificationCommandsText,
    8,
  );
  const nonGoals = splitSimpleDraftItems(editable.nonGoalsText, 6);

  if (goal) {
    lines.push(`goal: ${goal}`);
  }
  if (targetFiles.length > 0) {
    lines.push(`targetFiles: ${targetFiles.join(", ")}`);
  }
  if (verificationCommands.length > 0) {
    lines.push(`verificationCommands: ${verificationCommands.join(", ")}`);
  }
  if (nonGoals.length > 0) {
    lines.push(`nonGoals: ${nonGoals.join(", ")}`);
  }

  return lines.join("\n");
}

function toUiErrorMessage(error: unknown, fallback: string) {
  if (error instanceof Error && error.message.trim()) {
    return error.message;
  }

  return fallback;
}

function isAutoFollowUpNonRetryableError(message: string) {
  const normalized = message.toLowerCase();
  return (
    normalized.includes("런타임 api 호출 실패 (400,") ||
    normalized.includes("런타임 api 호출 실패 (401,") ||
    normalized.includes("런타임 api 호출 실패 (403,") ||
    normalized.includes("런타임 api 호출 실패 (404,") ||
    normalized.includes("런타임 api 호출 실패 (409,") ||
    normalized.includes("검증 실패:")
  );
}

function summarizeActiveTask(snapshot: RuntimeSnapshot) {
  const liveState = snapshot.liveState;
  if (!liveState || typeof liveState !== "object") {
    return null;
  }

  const activeTask = (liveState as Record<string, unknown>).activeTask;
  if (!activeTask || typeof activeTask !== "object") {
    return null;
  }

  const workId = (activeTask as Record<string, unknown>).workId;
  const status = (activeTask as Record<string, unknown>).status;
  const title = (activeTask as Record<string, unknown>).title;
  if (typeof workId !== "string" || !workId.trim()) {
    return null;
  }

  return {
    workId: workId.trim(),
    status: typeof status === "string" && status.trim() ? status.trim() : "unknown",
    title: typeof title === "string" && title.trim() ? title.trim() : "",
  };
}

function parseWorkIdTimestampMs(workId: string): number {
  const pattern = /(\d{8})-(\d{9})/g;
  const matches = [...workId.matchAll(pattern)];
  const latest = matches.at(-1);
  if (!latest) {
    return Number.NEGATIVE_INFINITY;
  }

  const datePart = latest[1];
  const timePart = latest[2];
  const iso = `${datePart.slice(0, 4)}-${datePart.slice(4, 6)}-${datePart.slice(6, 8)}T${timePart.slice(0, 2)}:${timePart.slice(2, 4)}:${timePart.slice(4, 6)}.${timePart.slice(6, 9)}Z`;
  const parsed = Date.parse(iso);
  return Number.isFinite(parsed) ? parsed : Number.NEGATIVE_INFINITY;
}

function extractRelatedWorkId(task: WorkTask): string | null {
  const candidates = [task.title, ...(task.dod ?? [])]
    .map((value) => value?.trim())
    .filter((value): value is string => Boolean(value));
  const patterns = [
    /\[follow-up:(work-[^\]\s]+)\]/i,
    /\b(?:relatedWorkId|originWorkId)\s*[:=]\s*(work-[a-z0-9-]+)/i,
    /\brelated\s*[:=]\s*(work-[a-z0-9-]+)/i,
    /\(\s*related:\s*(work-[^) \t]+)\s*\)/i,
  ];

  for (const text of candidates) {
    for (const pattern of patterns) {
      const matched = text.match(pattern);
      const candidate = matched?.[1]?.trim();
      if (candidate && candidate !== task.workId) {
        return candidate;
      }
    }
  }

  return null;
}

function toFriendlyTaskTitle(task: WorkTask): string {
  const base = task.title?.trim();
  if (!base) {
    return task.workId;
  }

  const normalized = base
    .replace(/^\[follow-up:[^\]]+\]\s*/i, "")
    .replace(/COMPOUND\s+후속\s+작업\s+착수/gi, "후속 작업 진행")
    .replace(
      /\s*[-|]\s*(?:originWorkId|relatedWorkId|originTitle|relatedTitle|internalMarker)\s*:\s*.*$/i,
      "",
    )
    .replace(/\s+/g, " ")
    .trim();

  return normalized || base;
}

type CodeChangeDodEvidenceItem = {
  key: "orchestratorBriefConfirmed" | "workerReviewed" | "dashboardReflected";
  label: string;
  pattern: RegExp;
};

const CODE_CHANGE_DOD_EVIDENCE_ITEMS: CodeChangeDodEvidenceItem[] = [
  {
    key: "orchestratorBriefConfirmed",
    label: "Orchestrator brief 확정",
    pattern: /(?:orchestrator|chief)\s*brief.*(?:작성|확정)|(?:orchestrator|chief)\s*brief.*confirmed/i,
  },
  {
    key: "workerReviewed",
    label: "Worker 리뷰 완료",
    pattern: /worker.*리뷰|worker.*reviewed|lead\s*\/?\s*member.*리뷰|lead\s*\/?\s*member.*reviewed/i,
  },
  {
    key: "dashboardReflected",
    label: "CEO Dashboard 반영",
    pattern: /ceo.*(?:dashboard|대시보드).*(?:반영|reflected)|(?:dashboard|대시보드).*(?:reflected|반영)/i,
  },
];

function buildCodeChangeDodEvidence(task: WorkTask) {
  const dodLines = (task.dod ?? [])
    .map((line) => line.trim())
    .filter((line) => line.length > 0);
  if (dodLines.length === 0) {
    return null;
  }

  const matchedKeys = new Set<CodeChangeDodEvidenceItem["key"]>();
  for (const line of dodLines) {
    for (const item of CODE_CHANGE_DOD_EVIDENCE_ITEMS) {
      if (item.pattern.test(line)) {
        matchedKeys.add(item.key);
      }
    }
  }

  if (matchedKeys.size !== CODE_CHANGE_DOD_EVIDENCE_ITEMS.length) {
    return null;
  }

  const passed = isCompletedTaskStatus(task.status);
  return CODE_CHANGE_DOD_EVIDENCE_ITEMS.map((item) => ({
    key: item.key,
    label: item.label,
    passed,
  }));
}

function sortWorkTasksByLatest(tasks: WorkTask[], events: RuntimeEvent[]): WorkTask[] {
  if (tasks.length <= 1) {
    return tasks;
  }

  const latestEventTimestampByWorkId = new Map<string, number>();
  for (const event of events) {
    const workId = event.workId?.trim();
    if (!workId || workId === "-") {
      continue;
    }

    const parsedTimestamp = Date.parse(event.timestamp || "");
    if (!Number.isFinite(parsedTimestamp)) {
      continue;
    }

    const previous = latestEventTimestampByWorkId.get(workId);
    if (previous === undefined || parsedTimestamp > previous) {
      latestEventTimestampByWorkId.set(workId, parsedTimestamp);
    }
  }

  const originalIndex = new Map<string, number>();
  tasks.forEach((task, index) => {
    originalIndex.set(task.workId, index);
  });

  const resolveTaskTimestamp = (task: WorkTask) => {
    const normalizedWorkId = task.workId?.trim() ?? "";
    const fromEvent = latestEventTimestampByWorkId.get(normalizedWorkId);
    if (typeof fromEvent === "number") {
      return fromEvent;
    }
    return parseWorkIdTimestampMs(normalizedWorkId);
  };

  return [...tasks].sort((a, b) => {
    const timestampDiff = resolveTaskTimestamp(b) - resolveTaskTimestamp(a);
    if (timestampDiff !== 0) {
      return timestampDiff;
    }

    return (originalIndex.get(b.workId) ?? 0) - (originalIndex.get(a.workId) ?? 0);
  });
}

export async function dashboardLoader() {
  const [agents, logs, goals] = await Promise.all([
    listAgents(),
    listCommunicationLogs(),
    listGoalCards(),
  ]);

  return {
    agentCount: agents.length,
    logCount: logs.length,
    goalCount: goals.length,
    blockedGoalCount: goals.filter((goal) => goal.status === "blocked").length,
  };
}

export function DashboardPage() {
  const queryClient = useQueryClient();
  usePageTitle("Spatial Agent Canvas");
  const summary = useLoaderData() as Awaited<ReturnType<typeof dashboardLoader>>;
  const [isAddPanelOpen, setAddPanelOpen] = useState(false);
  const [isOrgPanelOpen, setOrgPanelOpen] = useState(false);
  const [isLogTerminalOpen, setIsLogTerminalOpen] = useState(false);
  const [loadedLayoutWorkdir, setLoadedLayoutWorkdir] = useState("");
  const { workdir, workdirs } = useRuntimeControlStore();
  const normalizedWorkdir = workdir.trim();
  const [activeDragId, setActiveDragId] = useState<string | null>(null);
  const [activityNowMs, setActivityNowMs] = useState(() => Date.now());
  const [selectedChiefGroupId, setSelectedChiefGroupId] = useState("");
  const [directiveInstruction, setDirectiveInstruction] = useState("");
  const [directiveInputMode, setDirectiveInputMode] = useState<"simple" | "advanced">("simple");
  const [simpleDirectiveDraft, setSimpleDirectiveDraft] =
    useState<RuntimeDirectiveDraftResponse | null>(null);
  const [simpleDirectiveDraftEdit, setSimpleDirectiveDraftEdit] =
    useState<SimpleDirectiveDraftEditable | null>(null);
  const [simpleDraftChecklist, setSimpleDraftChecklist] = useState<SimpleDraftChecklist>(
    EMPTY_SIMPLE_DRAFT_CHECKLIST,
  );
  const [directivePriority, setDirectivePriority] = useState<"low" | "medium" | "high">("high");
  const [directiveRiskLevel, setDirectiveRiskLevel] = useState<RuntimeRiskLevel>("low");
  const [directiveOperatingMode, setDirectiveOperatingMode] =
    useState<RuntimeOperatingMode>("adaptive");
  const [directiveMessage, setDirectiveMessage] = useState("");
  const [directiveComplexityWarning, setDirectiveComplexityWarning] = useState<string | null>(null);
  const [autoFollowUpEnabled, setAutoFollowUpEnabled] = useState(false);
  const [activeExecutionMessage, setActiveExecutionMessage] = useState("");
  const [isTaskListExpanded, setIsTaskListExpanded] = useState(false);
  const [focusedStage, setFocusedStage] = useState<ExecutionStage>("PLAN");
  const [scalingFeed, setScalingFeed] = useState<ScalingFeedItem[]>([]);
  const [scalingPolicyDraft, setScalingPolicyDraft] =
    useState<RuntimeScalingPolicy>(DEFAULT_SCALING_POLICY);
  const [executionSettingsDraft, setExecutionSettingsDraft] =
    useState<RuntimeExecutionSettings>(DEFAULT_EXECUTION_SETTINGS);
  const [memberScorePolicyPreviewResult, setMemberScorePolicyPreviewResult] =
    useState<RuntimeMemberScorePolicyPreviewResponse | null>(null);
  const [memberScorePolicyApproveResult, setMemberScorePolicyApproveResult] =
    useState<RuntimeMemberScorePolicyApproveResponse | null>(null);
  const [memberScorePolicyApplyResult, setMemberScorePolicyApplyResult] =
    useState<RuntimeMemberScorePolicyApplyResponse | null>(null);
  const [memberScorePolicyRollbackResult, setMemberScorePolicyRollbackResult] =
    useState<RuntimeMemberScorePolicyRollbackResponse | null>(null);
  const [approvalActor, setApprovalActor] = useState(() =>
    readLocalStorageValue(APPROVAL_USER_ID_KEY, "ceo-user"),
  );
  const [approvalToken, setApprovalToken] = useState(() =>
    readLocalStorageValue(APPROVAL_USER_TOKEN_KEY, ""),
  );
  const [activeApprovalItemId, setActiveApprovalItemId] = useState("");
  
  const sensors = useSensors(
    useSensor(MouseSensor, {
      activationConstraint: {
        distance: 5,
      },
    }),
    useSensor(TouchSensor, {
      activationConstraint: {
        delay: 250,
        tolerance: 5,
      },
    })
  );

  const { setNodeRef: setCanvasDroppableRef } = useDroppable({
    id: "canvas-background",
    data: { type: "background" },
  });

  const updateMutation = useMutation({
    mutationFn: (args: { agentId: string; reportsTo: string | null }) => 
      updateAgent(normalizedWorkdir, args.agentId, { reportsTo: args.reportsTo }),
    onSuccess: () => {
      void queryClient.invalidateQueries({ queryKey: queryKeys.agents.list(normalizedWorkdir) });
      void queryClient.invalidateQueries({ queryKey: queryKeys.runtime.orgChart(normalizedWorkdir) });
      void queryClient.invalidateQueries({
        queryKey: ["runtime", "scaling-status", normalizedWorkdir],
      });
    },
  });

  const handleDragStart = (event: DragStartEvent) => {
    if (event.active.data.current?.type === "org-reorder") {
      setActiveDragId(event.active.data.current.agentId);
    }
  };

  const handleDragEnd = (event: DragEndEvent) => {
    setActiveDragId(null);
    const { active, over } = event;

    if (!over || !active.data.current || active.data.current.type !== "org-reorder") {
      return;
    }

    const sourceAgentId = active.data.current.agentId;
    const targetId = over.id as string;

    // 1. 배경에 드롭한 경우 -> 상급자 해제 (CEO 소속으로)
    if (targetId === "canvas-background") {
      updateMutation.mutate({ agentId: sourceAgentId, reportsTo: null });
      return;
    }

    // 2. 다른 에이전트 카드 위에 드롭한 경우
    if (sourceAgentId !== targetId) {
      const sourceAgent = agentsQuery.data?.find(a => a.id === sourceAgentId);
      // 이미 해당 상급자 소속이면 무시
      if (sourceAgent?.reportsTo === targetId) return;

      updateMutation.mutate({ agentId: sourceAgentId, reportsTo: targetId });
    }
  };

  const [agentActivityMap, setAgentActivityMap] = useState<Record<string, RuntimeEvent>>({});
  const [agentActivityHistoryMap, setAgentActivityHistoryMap] = useState<Record<string, RuntimeEvent[]>>({});
  const [reportModalTask, setReportModalTask] = useState<{
    workdir: string;
    workId: string;
    title: string;
  } | null>(null);
  const [isReportHubOpen, setIsReportHubOpen] = useState(false);
  const [reportHubWorkdir, setReportHubWorkdir] = useState("");
  const [seenReportWorkIdsByWorkdir, setSeenReportWorkIdsByWorkdir] = useState<
    Record<string, string[]>
  >({});
  const [reportRefetchKey, setReportRefetchKey] = useState(0);
  const autoFollowUpSubmittedKeysRef = useRef<Set<string>>(new Set());
  const autoFollowUpSubmittingRef = useRef(false);
  const autoFollowUpRetryAfterMsRef = useRef(0);
  const autoFollowUpStopAfterCurrentRef = useRef(false);
  const [reportingPulses, setReportingPulses] = useState<Array<{ from: string; to: string; id: string }>>([]);
  const [commandPulses, setCommandPulses] = useState<Array<{ from: string; to: string; id: string }>>([]);
  const [receivingState, setReceivingState] = useState<Record<string, boolean>>({});
  // Phase 57: runtime-level pause state
  const [runtimePaused, setRuntimePaused] = useState(false);
  // Phase 60: per-agent progress percent from WORK stdout (workId -> pct)
  const [agentProgressMap, setAgentProgressMap] = useState<Record<string, number>>({});
  const previousActivityRef = useRef<Record<string, boolean>>({});
  const storedPositionIdsRef = useRef<Set<string>>(new Set());
  const layoutFetchSeqRef = useRef(0);

  const markReportWorkIdsAsSeen = useCallback((workdir: string, workIds: string[]) => {
    const normalized = workdir.trim();
    if (!normalized || workIds.length === 0) {
      return;
    }

    setSeenReportWorkIdsByWorkdir((previous) => {
      const existing = previous[normalized] ?? readSeenReportWorkIds(normalized);
      const merged = dedupeNonEmptyStrings([...existing, ...workIds]);
      if (merged.length === existing.length && merged.every((value, index) => value === existing[index])) {
        return previous;
      }

      saveSeenReportWorkIds(normalized, merged);
      return {
        ...previous,
        [normalized]: merged,
      };
    });
  }, []);

  const toggleAddPanel = () => {
    const nextOpen = !isAddPanelOpen;
    if (nextOpen && normalizedWorkdir) {
      void queryClient.fetchQuery({
        queryKey: queryKeys.runtime.agentGuidelines(normalizedWorkdir),
        queryFn: () => getRuntimeAgentGuidelines(normalizedWorkdir),
        staleTime: 0,
      }).catch(() => undefined);
    }
    setAddPanelOpen(nextOpen);
  };

  // Spatial State
  const {
    zoom,
    setZoom,
    pan,
    setPan,
    openWindows,
    agentPositions,
    agentSizes,
    updateAgentPosition,
    updateAgentSize,
    registerAgentAliases,
    agentBusy,
  } = useTerminalStore();

  // 줌을 고려한 커스텀 충돌 감지 로직
  const zoomAwareCollisionDetection: CollisionDetection = ({
    active,
    droppableContainers,
    pointerCoordinates,
  }) => {
    if (!pointerCoordinates) return [];

    // 배경 드롭(CEO 복귀) 우선 확인
    const backgroundContainer = droppableContainers.find(c => c.id === "canvas-background");
    
    // 에이전트 카드들만 필터링
    const agentContainers = droppableContainers.filter(c => 
      c.id !== "canvas-background" && c.id !== active.id
    );

    // 마우스 포인터 아래에 있는 카드 찾기
    const collisions = agentContainers
      .map((container) => {
      const rect = container.rect.current;
      if (!rect) {
        return null;
      }

      // dnd-kit이 이미 Viewport rect를 제공하므로, 
      // 포인터가 해당 사각형 안에 있는지 확인
      const isHit = 
        pointerCoordinates.x >= rect.left &&
        pointerCoordinates.x <= rect.right &&
        pointerCoordinates.y >= rect.top &&
        pointerCoordinates.y <= rect.bottom;

      return isHit ? { id: container.id } : null;
    })
      .filter(
        (collision): collision is { id: string | number } => collision !== null,
      );

    // 겹치는 카드가 있다면 가장 위에 있는 것(또는 첫 번째 것) 반환
    if (collisions.length > 0) {
      return collisions;
    }

    // 카드와 겹치지 않으면 배경(CEO 복귀용) 반환
    return backgroundContainer ? [{ id: backgroundContainer.id }] : [];
  };
  const canvasRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const timer = window.setInterval(() => {
      setActivityNowMs(Date.now());
    }, 15_000);

    return () => {
      window.clearInterval(timer);
    };
  }, []);

  const agentsQuery = useQuery({
    queryKey: queryKeys.agents.list(normalizedWorkdir || "none"),
    queryFn: () => listAgents(normalizedWorkdir),
    enabled: !!normalizedWorkdir,
  });

  const orgChartQuery = useQuery({
    queryKey: queryKeys.runtime.orgChart(normalizedWorkdir || "none"),
    queryFn: () => getRuntimeOrgChart(normalizedWorkdir),
    enabled: !!normalizedWorkdir,
    staleTime: 10_000,
  });

  const runtimeStatusQuery = useQuery({
    queryKey: queryKeys.runtime.status(normalizedWorkdir || "none"),
    queryFn: () => getRuntimeStatus(normalizedWorkdir),
    enabled: !!normalizedWorkdir,
    staleTime: 2_000,
    // WebSocket이 실시간으로 캐시를 업데이트하므로 HTTP 폴링 불필요
    refetchInterval: false,
  });

  const selectedGroupId =
    selectedChiefGroupId ||
    orgChartQuery.data?.groups.find((group) => !!group.chiefAgentId)?.groupId ||
    orgChartQuery.data?.groups[0]?.groupId ||
    "";
  const hasChiefTarget =
    (orgChartQuery.data?.groups ?? []).some((group) => !!group.chiefAgentId) ||
    false;

  const scalingPolicyQuery = useQuery({
    queryKey: queryKeys.runtime.scalingPolicy(normalizedWorkdir || "none"),
    queryFn: () => getRuntimeScalingPolicy(normalizedWorkdir),
    enabled: !!normalizedWorkdir,
    staleTime: 10_000,
  });

  const scalingStatusQuery = useQuery({
    queryKey: queryKeys.runtime.scalingStatus(
      normalizedWorkdir || "none",
      selectedGroupId || "none",
    ),
    queryFn: () => getRuntimeScalingStatus(normalizedWorkdir, selectedGroupId),
    enabled: !!normalizedWorkdir && !!selectedGroupId,
    staleTime: 5_000,
  });

  const runtimeSettingsQuery = useQuery({
    queryKey: ["runtime", "settings"],
    queryFn: getRuntimeSettings,
    staleTime: 10_000,
    refetchOnWindowFocus: false,
  });

  const runtimeWorktreesQuery = useQuery({
    queryKey: ["runtime", "worktrees", normalizedWorkdir || "none"],
    queryFn: () => getRuntimeWorktrees(normalizedWorkdir),
    enabled: !!normalizedWorkdir,
    staleTime: 5_000,
  });
  const runtimeWorktreeItems: RuntimeWorktreeItem[] = runtimeWorktreesQuery.data?.items ?? [];

  const runtimeMetricsQuery = useQuery({
    queryKey: queryKeys.runtime.metrics(normalizedWorkdir || "none", 1200),
    queryFn: () => getRuntimeMetrics(normalizedWorkdir, { limit: 1200 }),
    enabled: !!normalizedWorkdir,
    staleTime: 5_000,
    refetchInterval: 30_000,
  });
  const experienceStatsQuery = useQuery({
    queryKey: ["runtime", "experience-stats", normalizedWorkdir || "none"],
    queryFn: () => getExperienceStats(normalizedWorkdir!),
    enabled: !!normalizedWorkdir,
    staleTime: 30_000,
    refetchInterval: 60_000,
  });
  const experienceStats: ExperienceStats | undefined = experienceStatsQuery.data;
  const experienceTimelineQuery = useQuery({
    queryKey: ["runtime", "experience-timeline", normalizedWorkdir || "none"],
    queryFn: () => getExperienceTimeline(normalizedWorkdir!, 30),
    enabled: !!normalizedWorkdir,
    staleTime: 30_000,
    refetchInterval: 60_000,
  });
  const experienceTimeline: ExperienceTimeline | undefined =
    experienceTimelineQuery.data;
  const nextDirectiveSuggestionQuery = useQuery({
    queryKey: [
      "runtime",
      "next-directive-suggestion",
      normalizedWorkdir || "none",
    ],
    queryFn: () => getNextDirectiveSuggestion(normalizedWorkdir!),
    enabled: !!normalizedWorkdir,
    staleTime: 30_000,
    refetchInterval: 60_000,
  });
  const nextDirectiveSuggestion: NextDirectiveSuggestion | undefined =
    nextDirectiveSuggestionQuery.data;

  // Phase 33: Agent Heatmap
  const agentHeatmapQuery = useQuery({
    queryKey: ["runtime", "agent-heatmap", normalizedWorkdir || "none"],
    queryFn: () => getAgentHeatmap(normalizedWorkdir!),
    enabled: !!normalizedWorkdir,
    staleTime: 60_000,
    refetchInterval: 120_000,
  });
  const agentHeatmap: AgentHeatmap | undefined = agentHeatmapQuery.data;

  // Phase 42: 사이클 완료율
  const cycleCompletionQuery = useQuery({
    queryKey: ["runtime", "cycle-completion", normalizedWorkdir || "none"],
    queryFn: () => getCycleCompletion(normalizedWorkdir!),
    enabled: !!normalizedWorkdir,
    staleTime: 30_000,
    refetchInterval: 30_000,
  });
  const cycleCompletion: CycleCompletion | undefined = cycleCompletionQuery.data;

  // Phase 49: CEO 지시 이력
  const directiveHistoryQuery = useQuery({
    queryKey: ["runtime", "directive-history", normalizedWorkdir || "none"],
    queryFn: () => getDirectiveHistory(normalizedWorkdir!),
    enabled: !!normalizedWorkdir,
    staleTime: 60_000,
    refetchInterval: 60_000,
  });
  const directiveHistory: DirectiveHistory | undefined = directiveHistoryQuery.data;

  const stageInputTokenSummaries = runtimeMetricsQuery.data?.stageInputTokens ?? [];
  const stageTokenCalibrationSummaries =
    runtimeMetricsQuery.data?.stageTokenCalibration ?? [];
  const contextWarnings = runtimeMetricsQuery.data?.contextWarnings ?? [];
  const latestContextWarning = contextWarnings[0];
  const memberScoreTuning = runtimeMetricsQuery.data?.memberScoreTuning;
  const memberScoreRecommendationDistance = memberScoreTuning
    ? memberScorePolicyDistance(memberScoreTuning.current, memberScoreTuning.recommended)
    : null;

  const reportWorkdirOptions = useMemo(
    () =>
      dedupeNonEmptyStrings([
        normalizedWorkdir,
        ...(runtimeSettingsQuery.data?.workdirs ?? []),
        ...workdirs,
      ]),
    [normalizedWorkdir, runtimeSettingsQuery.data?.workdirs, workdirs],
  );

  useEffect(() => {
    if (!normalizedWorkdir) {
      setReportHubWorkdir("");
      return;
    }

    setReportHubWorkdir(normalizedWorkdir);
    setSeenReportWorkIdsByWorkdir((previous) => {
      if (previous[normalizedWorkdir]) {
        return previous;
      }
      return {
        ...previous,
        [normalizedWorkdir]: readSeenReportWorkIds(normalizedWorkdir),
      };
    });
  }, [normalizedWorkdir]);

  useEffect(() => {
    if (reportHubWorkdir && reportWorkdirOptions.includes(reportHubWorkdir)) {
      return;
    }
    setReportHubWorkdir(reportWorkdirOptions[0] ?? "");
  }, [reportHubWorkdir, reportWorkdirOptions]);

  const isSimpleDirectiveMode = directiveInputMode === "simple";
  const directiveInstructionTrimmed = directiveInstruction.trim();
  const hasSimpleDraftReady =
    isSimpleDirectiveMode &&
    !!simpleDirectiveDraft &&
    !!simpleDirectiveDraftEdit &&
    simpleDirectiveDraft.sourceInstruction.trim() === directiveInstructionTrimmed;
  const canSubmitSimpleDraft =
    hasSimpleDraftReady &&
    simpleDraftChecklist.scopeReviewed &&
    simpleDraftChecklist.verificationReviewed;

  const saveScalingPolicyMutation = useMutation({
    mutationFn: (policy: RuntimeScalingPolicy) =>
      saveRuntimeScalingPolicy({
        workdir: normalizedWorkdir,
        ...policy,
      }),
    onSuccess: () => {
      setDirectiveMessage("Capacity 정책을 저장했습니다.");
      void queryClient.invalidateQueries({
        queryKey: queryKeys.runtime.scalingPolicy(normalizedWorkdir),
      });
      void queryClient.invalidateQueries({
        queryKey: queryKeys.runtime.scalingStatus(normalizedWorkdir, selectedGroupId || "none"),
      });
    },
    onError: (error) => {
      setDirectiveMessage(
        `Capacity 정책 저장 실패: ${toUiErrorMessage(error, "정책 저장 중 오류가 발생했습니다.")}`,
      );
    },
  });

  const previewMemberScorePolicyMutation = useMutation({
    mutationFn: (policy?: RuntimeMemberScorePolicy) =>
      previewRuntimeMemberScorePolicy({
        workdir: normalizedWorkdir,
        policy,
      }),
    onSuccess: (response) => {
      setMemberScorePolicyPreviewResult(response);
      setDirectiveMessage(
        `추천 정책 드라이런 완료 (Δ ${response.recommendationDistanceBefore} -> ${response.recommendationDistanceAfter})`,
      );
    },
    onError: (error) => {
      setDirectiveMessage(
        `추천 정책 드라이런 실패: ${toUiErrorMessage(error, "member score dry-run 중 오류가 발생했습니다.")}`,
      );
    },
  });

  const approveMemberScorePolicyMutation = useMutation({
    mutationFn: (policy?: RuntimeMemberScorePolicy) =>
      approveRuntimeMemberScorePolicy({
        workdir: normalizedWorkdir,
        policy,
      }),
    onSuccess: (response) => {
      setMemberScorePolicyApproveResult(response);
      setDirectiveMessage(
        `정책 승인 토큰 발급 완료: ${response.approvalId} (만료 ${response.approvalExpiresAt})`,
      );
    },
    onError: (error) => {
      setDirectiveMessage(
        `추천 정책 승인 실패: ${toUiErrorMessage(error, "member score approve 중 오류가 발생했습니다.")}`,
      );
    },
  });

  const applyMemberScorePolicyMutation = useMutation({
    mutationFn: (payload: { policy?: RuntimeMemberScorePolicy; approvalId?: string }) =>
      applyRuntimeMemberScorePolicy({
        workdir: normalizedWorkdir,
        policy: payload.policy,
        approvalId: payload.approvalId,
      }),
    onSuccess: (response) => {
      setMemberScorePolicyApplyResult(response);
      setDirectiveMessage(
        `추천 member score 정책 적용 완료 (Δ ${response.recommendationDistanceBefore} -> ${response.recommendationDistanceAfter})`,
      );
      void queryClient.invalidateQueries({
        queryKey: queryKeys.runtime.metrics(normalizedWorkdir || "none", 1200),
      });
    },
    onError: (error) => {
      setDirectiveMessage(
        `추천 정책 적용 실패: ${toUiErrorMessage(error, "member score 정책 적용 중 오류가 발생했습니다.")}`,
      );
    },
  });

  const rollbackMemberScorePolicyMutation = useMutation({
    mutationFn: (note?: string) =>
      rollbackRuntimeMemberScorePolicy({
        workdir: normalizedWorkdir,
        note,
      }),
    onSuccess: (response) => {
      setMemberScorePolicyRollbackResult(response);
      setDirectiveMessage(
        `member score 정책 롤백 완료 (Δ ${response.recommendationDistanceBefore} -> ${response.recommendationDistanceAfter})`,
      );
      void queryClient.invalidateQueries({
        queryKey: queryKeys.runtime.metrics(normalizedWorkdir || "none", 1200),
      });
    },
    onError: (error) => {
      setDirectiveMessage(
        `정책 롤백 실패: ${toUiErrorMessage(error, "member score 롤백 중 오류가 발생했습니다.")}`,
      );
    },
  });

  const reconcileScalingMutation = useMutation({
    mutationFn: (reason: string) =>
      reconcileRuntimeScaling({
        workdir: normalizedWorkdir,
        chiefGroupId: selectedGroupId || undefined,
        reason,
      }),
    onSuccess: (result) => {
      setDirectiveMessage(`Capacity reconcile 완료: ${result.state}`);
      queryClient.setQueryData(
        queryKeys.runtime.scalingStatus(normalizedWorkdir, result.status.chiefGroupId),
        result.status,
      );
      void queryClient.invalidateQueries({
        queryKey: queryKeys.runtime.orgChart(normalizedWorkdir),
      });
      void queryClient.invalidateQueries({
        queryKey: queryKeys.agents.list(normalizedWorkdir),
      });
    },
    onError: (error) => {
      setDirectiveMessage(
        `Capacity reconcile 실패: ${toUiErrorMessage(error, "reconcile 중 오류가 발생했습니다.")}`,
      );
    },
  });

  const draftDirectiveMutation = useMutation({
    mutationFn: (instruction: string) =>
      draftRuntimeDirective({
        workdir: normalizedWorkdir,
        instruction,
        operatingMode: directiveOperatingMode,
        riskLevel: directiveRiskLevel,
      }),
    onSuccess: (response) => {
      setSimpleDirectiveDraft(response);
      setSimpleDirectiveDraftEdit({
        goal: response.goal?.trim() || "",
        targetFilesText: joinSimpleDraftItems(response.targetFiles ?? []),
        verificationCommandsText: joinSimpleDraftItems(
          response.verificationCommands ?? [],
        ),
        nonGoalsText: joinSimpleDraftItems(response.nonGoals ?? []),
      });
      setSimpleDraftChecklist(EMPTY_SIMPLE_DRAFT_CHECKLIST);
      setDirectiveMessage("간단 모드 초안을 생성했습니다. scope/검증을 확인한 뒤 실행해 주세요.");
    },
    onError: (error) => {
      setDirectiveMessage(
        `초안 생성 실패: ${toUiErrorMessage(error, "directive 초안 생성 중 오류가 발생했습니다.")}`,
      );
    },
  });

  const submitDirectiveMutation = useMutation({
    mutationFn: (instruction: string) =>
      submitRuntimeDirective({
        workdir: normalizedWorkdir,
        instruction,
        priority: directivePriority,
        operatingMode: directiveOperatingMode,
        riskLevel: directiveRiskLevel,
        // backend가 지시문 의미를 기반으로 orchestrator를 자동 라우팅하도록 기본값을 사용한다.
        dueBy: toDirectiveDueBy(24),
      }),
    onSuccess: (response) => {
      setDirectiveInstruction("");
      setSimpleDirectiveDraft(null);
      setSimpleDirectiveDraftEdit(null);
      setSimpleDraftChecklist(EMPTY_SIMPLE_DRAFT_CHECKLIST);
      setDirectiveMessage(`Directive 등록 완료: ${response.directiveId}`);
      // Phase 54: Show complexity warning as amber alert if present
      setDirectiveComplexityWarning(response.complexityWarning ?? null);
      void queryClient.invalidateQueries({
        queryKey: queryKeys.runtime.status(normalizedWorkdir),
      });
      void queryClient.invalidateQueries({
        queryKey: queryKeys.runtime.scalingStatus(normalizedWorkdir, selectedGroupId || "none"),
      });
    },
    onError: (error) => {
      setDirectiveComplexityWarning(null);
      setDirectiveMessage(
        `Directive 실행 실패: ${toUiErrorMessage(error, "directive 실행 중 오류가 발생했습니다.")}`,
      );
    },
  });

  const saveExecutionSettingsMutation = useMutation({
    mutationFn: (execution: RuntimeExecutionSettings) => {
      const mergedWorkdirs = Array.from(
        new Set(
          [
            ...(runtimeSettingsQuery.data?.workdirs ?? []),
            ...workdirs,
            normalizedWorkdir,
          ]
            .map((value) => value.trim())
            .filter((value) => value.length > 0),
        ),
      );
      const workdirToSave =
        runtimeSettingsQuery.data?.workdir?.trim() ||
        normalizedWorkdir ||
        mergedWorkdirs[0] ||
        null;

      return saveRuntimeSettings({
        workdir: workdirToSave,
        workdirs: mergedWorkdirs,
        execution,
      });
    },
    onSuccess: (saved) => {
      queryClient.setQueryData(["runtime", "settings"], saved);
      setExecutionSettingsDraft(saved.execution);
      setDirectiveMessage("실행 권한/타임아웃 설정을 저장했습니다.");
    },
    onError: (error) => {
      setDirectiveMessage(
        `실행 설정 저장 실패: ${toUiErrorMessage(error, "실행 설정 저장 중 오류가 발생했습니다.")}`,
      );
    },
  });

  const deleteRuntimeWorktreeMutation = useMutation({
    mutationFn: (key: string) =>
      deleteRuntimeWorktree({
        workdir: normalizedWorkdir,
        key,
      }),
    onSuccess: (response) => {
      setDirectiveMessage(response.message);
      void queryClient.invalidateQueries({
        queryKey: ["runtime", "worktrees", normalizedWorkdir || "none"],
      });
    },
    onError: (error) => {
      setDirectiveMessage(
        `작업 워크트리 삭제 실패: ${toUiErrorMessage(
          error,
          "작업 워크트리 삭제 중 오류가 발생했습니다.",
        )}`,
      );
    },
  });

  const deleteAllRuntimeWorktreesMutation = useMutation({
    mutationFn: () =>
      deleteRuntimeWorktree({
        workdir: normalizedWorkdir,
        all: true,
      }),
    onSuccess: (response) => {
      setDirectiveMessage(response.message);
      void queryClient.invalidateQueries({
        queryKey: ["runtime", "worktrees", normalizedWorkdir || "none"],
      });
    },
    onError: (error) => {
      setDirectiveMessage(
        `작업 워크트리 전체 삭제 실패: ${toUiErrorMessage(
          error,
          "작업 워크트리 전체 삭제 중 오류가 발생했습니다.",
        )}`,
      );
    },
  });

  const createApprovalEventMutation = useMutation({
    mutationFn: async (item: StageInboxItem) => {
      if (!normalizedWorkdir) {
        throw new Error("workdir를 먼저 선택해 주세요.");
      }
      const orgChart = orgChartQuery.data;
      if (!orgChart) {
        throw new Error("조직도 데이터를 불러온 뒤 다시 시도해 주세요.");
      }

      const transition = resolveInboxTransition(item);
      if (!transition) {
        throw new Error("승인 이벤트를 만들 전환 정보를 찾지 못했습니다.");
      }

      const rule = orgChart.approvalRules.find(
        (approvalRule) => approvalRule.transitionKey === transition.transitionKey,
      );
      const requiredLevels: Array<"orchestrator" | "worker"> =
        rule?.requiredOrgLevels.length
          ? [...rule.requiredOrgLevels]
          : ["orchestrator"];

      const candidates = orgChart.nodes.filter(
        (node) =>
          node.approvableTransitions.includes(transition.transitionKey) &&
          requiredLevels.includes(node.orgLevel),
      );
      const scopedCandidates =
        selectedGroupId
          ? candidates.filter((node) => node.groupId === selectedGroupId)
          : candidates;
      const approver = scopedCandidates[0] ?? candidates[0];
      if (!approver) {
        throw new Error(
          `승인 가능한 에이전트를 찾을 수 없습니다 (${transition.transitionKey}).`,
        );
      }

      const validateResult = await validateRuntimeApproval({
        workdir: normalizedWorkdir,
        workId: item.workId,
        fromStage: transition.fromStage,
        toStage: transition.toStage,
        approverAgentId: approver.agentId,
        riskLevel: item.level === "critical" ? "high" : "unknown",
      });
      if (!validateResult.allowed) {
        throw new Error(
          validateResult.reason || "승인 검증이 거절되었습니다. approver를 점검해 주세요.",
        );
      }

      const needsUserApproval =
        validateResult.requiresUserApproval ||
        validateResult.transitionKey === "COMPOUND->CYCLE_END" ||
        item.requiresUserApproval === true;

      if (!needsUserApproval) {
        return {
          transitionKey: validateResult.transitionKey,
          userApproved: false,
        };
      }

      const userApproval = await recordRuntimeUserApproval(
        {
          workdir: normalizedWorkdir,
          workId: item.workId,
          transitionKey: validateResult.transitionKey,
          approved: true,
          note: "dashboard approval inbox",
        },
        {
          userId: approvalActor.trim() || "ceo-user",
          token: approvalToken.trim(),
        },
      );

      return {
        transitionKey: userApproval.transitionKey,
        userApproved: true,
      };
    },
    onMutate: (item) => {
      setActiveApprovalItemId(item.id);
    },
    onSuccess: async (result, item) => {
      setDirectiveMessage(
        result.userApproved
          ? `승인 이벤트 완료: ${result.transitionKey} (사용자 최종 승인 포함)`
          : `승인 이벤트 완료: ${result.transitionKey}`,
      );
      await queryClient.invalidateQueries({
        queryKey: queryKeys.runtime.status(normalizedWorkdir || "none"),
      });
      await queryClient.invalidateQueries({
        queryKey: queryKeys.runtime.orgChart(normalizedWorkdir || "none"),
      });
      await queryClient.invalidateQueries({
        queryKey: queryKeys.runtime.scalingStatus(
          normalizedWorkdir || "none",
          selectedGroupId || "none",
        ),
      });
      setActiveApprovalItemId((current) => (current === item.id ? "" : current));
    },
    onError: (error) => {
      setDirectiveMessage(
        `승인 이벤트 생성 실패: ${toUiErrorMessage(error, "승인 이벤트 생성 중 오류가 발생했습니다.")}`,
      );
      setActiveApprovalItemId("");
    },
    onSettled: () => {
      setActiveApprovalItemId("");
    },
  });

  // Phase 57: runtime-level pause/resume mutations
  const pauseRuntimeMutation = useMutation({
    mutationFn: () => pauseRuntime(normalizedWorkdir),
    onSuccess: () => setRuntimePaused(true),
  });

  const resumeRuntimeMutation = useMutation({
    mutationFn: () => resumeRuntime(normalizedWorkdir),
    onSuccess: () => setRuntimePaused(false),
  });

  const pauseTaskMutation = useMutation({
    mutationFn: (workId: string) => pauseTask(normalizedWorkdir, workId),
    onSuccess: (snapshot) => {
      queryClient.setQueryData(
        queryKeys.runtime.status(normalizedWorkdir || "none"),
        snapshot,
      );
    },
  });

  const resumeTaskMutation = useMutation({
    mutationFn: (workId: string) => resumeTask(normalizedWorkdir, workId),
    onSuccess: (snapshot) => {
      queryClient.setQueryData(
        queryKeys.runtime.status(normalizedWorkdir || "none"),
        snapshot,
      );
    },
  });

  const retryTaskMutation = useMutation({
    mutationFn: (workId: string) => retryTask(normalizedWorkdir, workId),
    onSuccess: (snapshot, workId) => {
      queryClient.setQueryData(
        queryKeys.runtime.status(normalizedWorkdir || "none"),
        snapshot,
      );
      setDirectiveMessage(`blocked 재시도 요청 완료: ${workId}`);
    },
    onError: (error) => {
      setDirectiveMessage(
        `blocked 재시도 실패: ${toUiErrorMessage(error, "blocked 재시도 중 오류가 발생했습니다.")}`,
      );
    },
  });

  const deleteTaskMutation = useMutation({
    mutationFn: (workId: string) => deleteTask(normalizedWorkdir, workId),
    onSuccess: (snapshot, workId) => {
      queryClient.setQueryData(
        queryKeys.runtime.status(normalizedWorkdir || "none"),
        snapshot,
      );
      setDirectiveMessage(`task 삭제 완료: ${workId}`);
    },
    onError: (error) => {
      setDirectiveMessage(
        `task 삭제 실패: ${toUiErrorMessage(error, "task 삭제 중 오류가 발생했습니다.")}`,
      );
    },
  });


  useEffect(() => {
    if (!normalizedWorkdir) {
      setSelectedChiefGroupId("");
      setScalingFeed([]);
      setDirectiveMessage("");
      setActiveExecutionMessage("");
      setMemberScorePolicyPreviewResult(null);
      setMemberScorePolicyApproveResult(null);
      setMemberScorePolicyApplyResult(null);
      setMemberScorePolicyRollbackResult(null);
      return;
    }

    if (orgChartQuery.data?.operatingMode) {
      setDirectiveOperatingMode(orgChartQuery.data.operatingMode);
    }
  }, [normalizedWorkdir, orgChartQuery.data, selectedChiefGroupId]);

  useEffect(() => {
    if (!scalingPolicyQuery.data?.policy) {
      return;
    }

    setScalingPolicyDraft(scalingPolicyQuery.data.policy);
  }, [scalingPolicyQuery.data]);

  useEffect(() => {
    if (!runtimeSettingsQuery.data?.execution) {
      return;
    }
    setExecutionSettingsDraft(runtimeSettingsQuery.data.execution);
  }, [runtimeSettingsQuery.data]);

  useEffect(() => {
    saveLocalStorageValue(APPROVAL_USER_ID_KEY, approvalActor);
  }, [approvalActor]);

  useEffect(() => {
    saveLocalStorageValue(APPROVAL_USER_TOKEN_KEY, approvalToken);
  }, [approvalToken]);

  useEffect(() => {
    agentsQuery.data?.forEach((agent) => {
      registerAgentAliases(agent.id, [
        agent.id,
        agent.roleName,
        agent.displayName,
        agent.type,
      ]);
    });
  }, [agentsQuery.data, registerAgentAliases]);

  useEffect(() => {
    if (!normalizedWorkdir) {
      setLoadedLayoutWorkdir("");
      storedPositionIdsRef.current = new Set();
      setZoom(1);
      return;
    }

    const requestSeq = layoutFetchSeqRef.current + 1;
    layoutFetchSeqRef.current = requestSeq;
    setLoadedLayoutWorkdir("");
    setZoom(1);

    void getAgentLayout(normalizedWorkdir)
      .then((layout) => {
        if (layoutFetchSeqRef.current !== requestSeq) {
          return;
        }

        storedPositionIdsRef.current = new Set(Object.keys(layout.positions));
        if (typeof layout.zoom === "number" && Number.isFinite(layout.zoom)) {
          setZoom(layout.zoom);
        }
        Object.entries(layout.positions).forEach(([agentId, position]) => {
          updateAgentPosition(agentId, position);
        });
        Object.entries(layout.sizes).forEach(([agentId, size]) => {
          updateAgentSize(agentId, size);
        });
      })
      .catch(() => {
        if (layoutFetchSeqRef.current !== requestSeq) {
          return;
        }

        storedPositionIdsRef.current = new Set();
      })
      .finally(() => {
        if (layoutFetchSeqRef.current !== requestSeq) {
          return;
        }

        setLoadedLayoutWorkdir(normalizedWorkdir);
      });
  }, [normalizedWorkdir, setZoom, updateAgentPosition, updateAgentSize]);

  useEffect(() => {
    if (!normalizedWorkdir || loadedLayoutWorkdir !== normalizedWorkdir) {
      return;
    }

    const agents = agentsQuery.data ?? [];
    if (agents.length === 0) {
      return;
    }

    const rect = canvasRef.current?.getBoundingClientRect();
    const viewportCenterX = rect ? rect.width / 2 : window.innerWidth / 2;
    const viewportCenterY = rect ? rect.height / 2 : window.innerHeight / 2;
    const worldCenterX = (viewportCenterX - pan.x) / zoom;
    const worldCenterY = (viewportCenterY - pan.y) / zoom;

    let missingIndex = 0;
    agents.forEach((agent) => {
      if (storedPositionIdsRef.current.has(agent.id)) {
        return;
      }

      if (agentPositions[agent.id]) {
        return;
      }

      const size = agentSizes[agent.id] ?? DEFAULT_AGENT_SIZE;
      const offset = missingIndex * CENTER_STACK_OFFSET;
      updateAgentPosition(agent.id, {
        x: worldCenterX - size.width / 2 + offset,
        y: worldCenterY - size.height / 2 + offset,
      });
      missingIndex += 1;
    });
  }, [
    agentPositions,
    agentSizes,
    agentsQuery.data,
    loadedLayoutWorkdir,
    normalizedWorkdir,
    pan.x,
    pan.y,
    zoom,
    updateAgentPosition,
  ]);

  useEffect(() => {
    if (!normalizedWorkdir || loadedLayoutWorkdir !== normalizedWorkdir) {
      return;
    }

    const agents = agentsQuery.data ?? [];
    const positions: Record<string, WindowPosition> = {};
    const sizes: Record<string, ElementSize> = {};

    agents.forEach((agent) => {
      if (agentPositions[agent.id]) {
        positions[agent.id] = agentPositions[agent.id];
      }

      if (agentSizes[agent.id]) {
        sizes[agent.id] = agentSizes[agent.id];
      }
    });

    const payload = { positions, sizes, zoom };
    const timeout = window.setTimeout(() => {
      void saveAgentLayout(normalizedWorkdir, payload).catch(() => {
        // no-op
      });
    }, 150);

    return () => window.clearTimeout(timeout);
  }, [
    normalizedWorkdir,
    loadedLayoutWorkdir,
    agentsQuery.data,
    agentPositions,
    agentSizes,
    zoom,
  ]);

  useEffect(() => {
    const prevBodyOverflow = document.body.style.overflow;
    const prevHtmlOverflow = document.documentElement.style.overflow;
    const prevBodyOverscroll = document.body.style.overscrollBehavior;

    document.body.style.overflow = "hidden";
    document.documentElement.style.overflow = "hidden";
    document.body.style.overscrollBehavior = "none";

    return () => {
      document.body.style.overflow = prevBodyOverflow;
      document.documentElement.style.overflow = prevHtmlOverflow;
      document.body.style.overscrollBehavior = prevBodyOverscroll;
    };
  }, []);

  // Handle Canvas Pan & Zoom
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;

    const handleWheelManual = (e: WheelEvent) => {
      // 오버레이나 팝업 내부에서의 스크롤은 캔버스 이동을 무시
      const target = e.target as HTMLElement;
      if (target.closest(".section-card") || target.closest(".add-agent-popover")) {
        return;
      }

      if (e.ctrlKey || e.metaKey) {
        e.preventDefault();
        const rect = canvas.getBoundingClientRect();
        const pointerX = e.clientX - rect.left;
        const pointerY = e.clientY - rect.top;

        const previousZoom = zoom;
        const zoomSpeed = 0.005;
        const delta = -e.deltaY * zoomSpeed;
        const nextZoom = clampZoom(previousZoom + delta);
        if (nextZoom === previousZoom) {
          return;
        }

        const worldX = (pointerX - pan.x) / previousZoom;
        const worldY = (pointerY - pan.y) / previousZoom;
        const nextPan = {
          x: pointerX - worldX * nextZoom,
          y: pointerY - worldY * nextZoom,
        };

        setZoom(nextZoom);
        setPan(nextPan);
      } else {
        setPan({ x: pan.x - e.deltaX, y: pan.y - e.deltaY });
      }
    };

    canvas.addEventListener("wheel", handleWheelManual, { passive: false });
    return () => canvas.removeEventListener("wheel", handleWheelManual);
  }, [zoom, pan, setZoom, setPan]);

  useEffect(() => {
    // workdir 변경(또는 초기화) 시 에이전트 활동 기록 초기화
    setAgentActivityMap({});
    setAgentActivityHistoryMap({});
    setScalingFeed([]);

    if (!normalizedWorkdir) {
      return;
    }

    const socket = new WebSocket(getRuntimeWebSocketUrl());

    socket.onopen = () => {
      socket.send(
        JSON.stringify({
          type: "runtime:subscribe",
          workdir: normalizedWorkdir,
        }),
      );
    };

    socket.onmessage = (event) => {
      try {
        const parsed = JSON.parse(String(event.data)) as unknown;
        if (!isRuntimeSocketMessage(parsed)) {
          return;
        }

        if (parsed.type === "runtime:snapshot" && parsed.payload.workdir) {
          // Dashboard에서도 스냅샷 캐시를 갱신해야 Stage UI가 즉시 반영된다.
          queryClient.setQueryData(
            queryKeys.runtime.status(parsed.payload.workdir),
            parsed.payload,
          );
          const summary = summarizeActiveTask(parsed.payload);
          if (!summary) {
            setActiveExecutionMessage("");
            return;
          }
          setActiveExecutionMessage(
            `실행 중: ${summary.workId} (${summary.status})${summary.title ? ` - ${summary.title}` : ""}`,
          );
          return;
        }

        if (parsed.type === "runtime:org_chart") {
          queryClient.setQueryData(
            queryKeys.runtime.orgChart(parsed.payload.workdir),
            parsed.payload,
          );
          setSelectedChiefGroupId((previous) => {
            if (!parsed.payload.groups.length) {
              return "";
            }
            if (
              previous &&
              parsed.payload.groups.some((group) => group.groupId === previous)
            ) {
              return previous;
            }
            return (
              parsed.payload.groups.find((group) => !!group.chiefAgentId)?.groupId ||
              parsed.payload.groups[0]?.groupId ||
              ""
            );
          });
          void queryClient.invalidateQueries({
            queryKey: ["runtime", "scaling-status", parsed.payload.workdir],
          });
          // 에이전트 목록도 갱신한다 (스케일링으로 인한 lead/member 추가/제거 반영)
          void queryClient.invalidateQueries({
            queryKey: queryKeys.agents.list(parsed.payload.workdir),
          });
          return;
        }

        if (parsed.type === "runtime:agent_stream") {
          // Server-side websocket subscription already filters by workdir.
          const activityEvent = toAgentActivityEvent(parsed);
          setAgentActivityMap((previous) => ({
            ...previous,
            [parsed.payload.agent]: activityEvent,
          }));
          setAgentActivityHistoryMap((previous) => {
            const history = previous[parsed.payload.agent] ?? [];
            return {
              ...previous,
              [parsed.payload.agent]: [activityEvent, ...history].slice(
                0,
                ACTIVITY_HISTORY_LIMIT,
              ),
            };
          });
          return;
        }

        if (
          parsed.type === "runtime:scaling" &&
          parsed.payload.workdir === normalizedWorkdir
        ) {
          queryClient.setQueryData(
            queryKeys.runtime.scalingStatus(
              normalizedWorkdir,
              parsed.payload.chiefGroupId,
            ),
            parsed.payload.status,
          );
          setScalingFeed((previous) => {
            const next: ScalingFeedItem = {
              id: `${parsed.payload.timestamp}-${parsed.payload.chiefGroupId}-${parsed.payload.eventType}`,
              timestamp: parsed.payload.timestamp,
              eventType: parsed.payload.eventType,
              state: parsed.payload.state,
              chiefGroupId: parsed.payload.chiefGroupId,
              reason: parsed.payload.reason,
              decisions: parsed.payload.decisions.map((decision) =>
                formatScalingDecision(decision),
              ),
            };
            return [next, ...previous].slice(0, SCALING_FEED_LIMIT);
          });
          // 에이전트가 추가/제거됐을 수 있으므로 목록과 org_chart를 갱신한다
          void queryClient.invalidateQueries({
            queryKey: queryKeys.agents.list(normalizedWorkdir),
          });
          void queryClient.invalidateQueries({
            queryKey: queryKeys.runtime.orgChart(normalizedWorkdir),
          });
          return;
        }

        if (
          parsed.type === "runtime:directive" &&
          parsed.payload.workdir === normalizedWorkdir
        ) {
          setDirectiveMessage(
            `[${parsed.payload.status}] ${parsed.payload.message}`,
          );
        }

        // cycle-summary 파일 저장 완료 신호 → 모달 내용 즉시 갱신
        if (
          parsed.type === "runtime:log" &&
          parsed.payload.workdir === normalizedWorkdir &&
          parsed.payload.line.includes("[cycle-summary] 저장 완료")
        ) {
          setReportRefetchKey((k) => k + 1);
        }

        // Phase 60: WORK 진행률 스트리밍 — stream="progress", line="PROGRESS:{pct}:{desc}"
        if (
          parsed.type === "runtime:log" &&
          parsed.payload.workdir === normalizedWorkdir &&
          parsed.payload.stream === "progress" &&
          parsed.payload.line.startsWith("PROGRESS:")
        ) {
          const parts = parsed.payload.line.split(":");
          // format: PROGRESS:{pct}:{desc}
          const pct = parts[1] ? parseInt(parts[1], 10) : NaN;
          const workId = parsed.payload.workId ?? "";
          if (!isNaN(pct) && pct >= 0 && pct <= 100 && workId) {
            setAgentProgressMap((prev) => ({ ...prev, [workId]: pct }));
          }
        }
      } catch {
        // no-op
      }
    };

    return () => {
      socket.close();
    };
  }, [normalizedWorkdir, queryClient]);

  const handleMouseDown = (e: React.MouseEvent) => {
    if (e.target !== canvasRef.current) return;
    const startX = e.clientX - pan.x;
    const startY = e.clientY - pan.y;

    const handleMouseMove = (moveEvent: MouseEvent) => {
      setPan({ x: moveEvent.clientX - startX, y: moveEvent.clientY - startY });
    };

    const handleMouseUp = () => {
      document.removeEventListener("mousemove", handleMouseMove);
      document.removeEventListener("mouseup", handleMouseUp);
    };

    document.addEventListener("mousemove", handleMouseMove);
    document.addEventListener("mouseup", handleMouseUp);
  };

  const agentEventsMap = useMemo(() => agentActivityMap, [agentActivityMap]);

  const agentExecutionSnapshots = useMemo<AgentExecutionSnapshot[]>(() => {
    const agents = agentsQuery.data ?? [];

    const statusPriority: Record<AgentExecutionStatus, number> = {
      busy: 0,
      active: 1,
      idle: 2,
    };

    return agents
      .map((agent) => {
        const latestEvent = agentEventsMap[agent.id] ?? agentEventsMap[agent.roleName];
        const historyFromId = agentActivityHistoryMap[agent.id] ?? [];
        const historyFromRole = agentActivityHistoryMap[agent.roleName] ?? [];
        const mergedHistory = [...historyFromId, ...historyFromRole]
          .sort(
            (a, b) =>
              Date.parse(b.timestamp || "1970-01-01T00:00:00Z") -
              Date.parse(a.timestamp || "1970-01-01T00:00:00Z"),
          )
          .filter((event, index, array) => {
            if (index === 0) {
              return true;
            }

            const previous = array[index - 1];
            return !(
              previous.timestamp === event.timestamp &&
              previous.message === event.message
            );
          })
          .slice(0, ACTIVITY_HISTORY_LIMIT);

        const busyRequestId = agentBusy[agent.id];
        const eventTimestampMs = latestEvent
          ? Date.parse(latestEvent.timestamp)
          : Number.NaN;
        const isRecentEvent =
          Number.isFinite(eventTimestampMs) &&
          activityNowMs - eventTimestampMs <= ACTIVITY_RECENT_MS;

        let status: AgentExecutionStatus = "idle";
        if (busyRequestId) {
          status = "busy";
        } else if (isRecentEvent) {
          status = "active";
        }

        const statusLabelMap: Record<AgentExecutionStatus, string> = {
          busy: "진행 중",
          active: "업데이트 중",
          idle: "대기 중",
        };

        const statusColorMap: Record<AgentExecutionStatus, string> = {
          busy: "#38bdf8",
          active: "#4ade80",
          idle: "#94a3b8",
        };

        const stageLabel = toFriendlyActivityStageLabel(latestEvent?.stage);
        const shortMessage = latestEvent
          ? truncateMessage(toFriendlyActivityMemo(latestEvent), 58)
          : "";
        const headline = busyRequestId
          ? "지시를 받아 업무를 진행하고 있어요."
          : latestEvent
            ? `${stageLabel} 단계를 진행하고 있어요.`
            : "새로운 지시를 기다리고 있어요.";
        const workRef = latestEvent?.workId || busyRequestId || "";
        const detailParts: string[] = [];
        if (workRef) {
          detailParts.push(`업무 번호: ${workRef}`);
        }
        if (shortMessage) {
          detailParts.push(`진행 메모: ${shortMessage}`);
        }
        const detail =
          detailParts.length > 0
            ? detailParts.join(" · ")
            : "지금은 다음 지시를 기다리고 있어요.";
        const updatedAgo = latestEvent
          ? formatRelativeTime(latestEvent.timestamp, activityNowMs)
          : "업데이트 없음";

        return {
          agentId: agent.id,
          status,
          statusLabel: statusLabelMap[status],
          statusColor: statusColorMap[status],
          headline,
          detail,
          updatedAgo,
          workRef,
          history: mergedHistory,
        };
      })
      .sort((a, b) => {
        const priorityDiff = statusPriority[a.status] - statusPriority[b.status];
        if (priorityDiff !== 0) {
          return priorityDiff;
        }

        return a.agentId.localeCompare(b.agentId);
      });
  }, [
    agentsQuery.data,
    agentActivityHistoryMap,
    agentBusy,
    agentEventsMap,
    activityNowMs,
  ]);

  const agentExecutionSummaryMap = useMemo(
    () =>
      Object.fromEntries(
        agentExecutionSnapshots.map((snapshot) => [snapshot.agentId, snapshot]),
      ),
    [agentExecutionSnapshots],
  );

  const executionStatusCounts = useMemo(
    () =>
      agentExecutionSnapshots.reduce(
        (acc, snapshot) => {
          acc.total += 1;
          acc[snapshot.status] += 1;
          return acc;
        },
        { total: 0, busy: 0, active: 0, idle: 0 },
      ),
    [agentExecutionSnapshots],
  );

  // 보고 애니메이션 트리거 (활동 종료 감지)
  useEffect(() => {
    const agents = agentsQuery.data ?? [];
    const currentActivity: Record<string, boolean> = {};
    
    agents.forEach(agent => {
      currentActivity[agent.id] = !!agentEventsMap[agent.id] || !!agentEventsMap[agent.roleName];
    });

    // 상태 변화 감지 및 애니메이션 트리거
    agents.forEach(agent => {
      const wasActive = previousActivityRef.current[agent.id];
      const isActive = currentActivity[agent.id];

      // A. 보고 애니메이션 (활동 종료: Active -> Inactive)
      if (wasActive && !isActive && agent.reportsTo) {
        const pulseId = `${agent.id}-report-${Date.now()}`;
        const targetId = agent.reportsTo!;
        setReportingPulses(prev => [...prev, { from: agent.id, to: targetId, id: pulseId }]);
        
        setTimeout(() => {
          setReceivingState(prev => ({ ...prev, [targetId]: true }));
          setTimeout(() => setReceivingState(prev => ({ ...prev, [targetId]: false })), 400);
        }, 1500);

        setTimeout(() => setReportingPulses(prev => prev.filter(p => p.id !== pulseId)), 1500);
      }

      // B. 지시 애니메이션 (활동 시작: Inactive -> Active)
      if (!wasActive && isActive) {
        // 이 에이전트가 관리하는 모든 하급자들 찾기
        const reports = agents.filter(a => a.reportsTo === agent.id);
        
        reports.forEach(report => {
          const pulseId = `${agent.id}-cmd-${report.id}-${Date.now()}`;
          setCommandPulses(prev => [...prev, { from: agent.id, to: report.id, id: pulseId }]);
          
          // 하급자가 지시를 받았을 때의 반응 (수신 효과)
          setTimeout(() => {
            setReceivingState(prev => ({ ...prev, [report.id]: true }));
            setTimeout(() => setReceivingState(prev => ({ ...prev, [report.id]: false })), 400);
          }, 1000); // 지시 패킷은 더 빠름 (1초)

          setTimeout(() => setCommandPulses(prev => prev.filter(p => p.id !== pulseId)), 1000);
        });
      }
    });

    previousActivityRef.current = currentActivity;
  }, [agentEventsMap, agentsQuery.data]);

  // 브랜치 컬러 매핑 계산 (groupId별 색상)
  const branchColorMap = useMemo(() => {
    const agents = agentsQuery.data ?? [];
    const groupIds = Array.from(new Set(agents.map(a => a.groupId).filter(Boolean)));
    const colorMap: Record<string, string> = {};
    const BRANCH_COLORS = ["#818cf8", "#34d399", "#fbbf24", "#f87171", "#60a5fa", "#a78bfa"];
    
    groupIds.forEach((groupId, index) => {
      const color = BRANCH_COLORS[index % BRANCH_COLORS.length];
      agents.filter(a => a.groupId === groupId).forEach(agent => {
        colorMap[agent.id] = color;
      });
    });
    return colorMap;
  }, [agentsQuery.data]);

  const selectedGroup = useMemo(
    () =>
      orgChartQuery.data?.groups.find((group) => group.groupId === selectedGroupId) ?? null,
    [orgChartQuery.data, selectedGroupId],
  );

  const currentScalingStatus =
    scalingStatusQuery.data ??
    (selectedGroupId
      ? (queryClient.getQueryData(
          queryKeys.runtime.scalingStatus(normalizedWorkdir, selectedGroupId),
        ) as RuntimeScalingStatus | undefined)
      : undefined);

  const runtimeSnapshot =
    runtimeStatusQuery.data ??
    (normalizedWorkdir
      ? (queryClient.getQueryData(
          queryKeys.runtime.status(normalizedWorkdir),
        ) as RuntimeSnapshot | undefined)
      : undefined);

  const runtimeStageContext = useMemo(() => {
    const fallback = {
      activeWorkId: "",
      activeTitle: "",
      activeStatus: "",
      currentStage: null as ExecutionStage | null,
      isCycleCompleted: false,
      stageProgress: buildStageProgress(null),
      stageSummary: "",
      inbox: [] as StageInboxItem[],
    };
    if (!runtimeSnapshot) {
      return fallback;
    }

    const sortedEvents = [...(runtimeSnapshot.events ?? [])].sort(
      (a, b) =>
        Date.parse(b.timestamp || "1970-01-01T00:00:00Z") -
        Date.parse(a.timestamp || "1970-01-01T00:00:00Z"),
    );
    const liveState =
      runtimeSnapshot.liveState && typeof runtimeSnapshot.liveState === "object"
        ? (runtimeSnapshot.liveState as Record<string, unknown>)
        : null;
    const activeTaskRaw = liveState?.activeTask;
    const activeTask =
      activeTaskRaw && typeof activeTaskRaw === "object"
        ? (activeTaskRaw as Record<string, unknown>)
        : null;
    const activeWorkId =
      typeof activeTask?.workId === "string" ? activeTask.workId.trim() : "";
    const activeTitle =
      typeof activeTask?.title === "string" ? activeTask.title.trim() : "";
    const activeStatus =
      typeof activeTask?.status === "string" ? activeTask.status.trim() : "";

    const sortedTasksByLatest = sortWorkTasksByLatest(runtimeSnapshot.tasks ?? [], sortedEvents);

    // Use the latest task ordering to avoid stale status override for duplicated workId entries.
    const taskStatusByWorkId = new Map<string, string>();
    for (const task of sortedTasksByLatest) {
      const workId = task.workId?.trim();
      if (!workId || taskStatusByWorkId.has(workId)) {
        continue;
      }
      taskStatusByWorkId.set(workId, task.status ?? "");
    }

    const latestTaskStatus = sortedTasksByLatest[0]?.status?.trim() ?? "";
    const resolvedActiveStatus = activeWorkId
      ? taskStatusByWorkId.get(activeWorkId)?.trim() || activeStatus
      : activeStatus || latestTaskStatus;

    const scopedEvents = activeWorkId
      ? sortedEvents.filter((event) => event.workId === activeWorkId)
      : sortedEvents;
    const latestStageEvent = scopedEvents.find(
      (event) => normalizeExecutionStage(event.stage) !== null,
    );
    const currentStageFromEvent = latestStageEvent
      ? normalizeExecutionStage(latestStageEvent.stage)
      : null;
    const currentStage =
      currentStageFromEvent ?? resolveStageFromTaskStatus(resolvedActiveStatus);
    const latestStageRaw =
      typeof latestStageEvent?.stage === "string"
        ? latestStageEvent.stage.trim().toUpperCase()
        : "";
    const isCycleCompleted =
      isCompletedTaskStatus(resolvedActiveStatus) ||
      isCompletedTaskStatus(latestTaskStatus) ||
      latestStageRaw === "CYCLE_END";

    const latestByWork = new Map<string, RuntimeEvent>();
    for (const event of sortedEvents) {
      const workId = event.workId?.trim();
      if (!workId || workId === "-" || latestByWork.has(workId)) {
        continue;
      }
      latestByWork.set(workId, event);
    }

    const inbox: StageInboxItem[] = [];
    for (const [workId, event] of latestByWork) {
      const normalizedStage = normalizeExecutionStage(event.stage);
      const stageUpper = (event.stage || "").toUpperCase();
      if (stageUpper === "BLOCKED") {
        // If the actual task has already progressed past the blocked gate,
        // the BLOCKED event is stale — use the real task status instead.
        const actualStatus = taskStatusByWorkId.get(workId) ?? "";
        const actualStage = resolveStageFromTaskStatus(actualStatus);

        if (actualStage === "REVIEW") {
          const transition = inferDefaultTransition("REVIEW");
          inbox.push({
            id: `review-${workId}-${event.timestamp}`,
            stage: "REVIEW",
            level: "attention",
            workId,
            title: event.title?.trim() || workId,
            reason: truncateMessage("REVIEW 증빙 확인 후 승인 또는 재작업 지시 필요", 110),
            updatedAt: event.timestamp,
            fromStage: transition?.fromStage,
            toStage: transition?.toStage,
            transitionKey: transition?.transitionKey,
            requiresUserApproval: false,
            hasRequiredStructuredFields: true,
          });
          continue;
        }

        if (actualStage === "WORK") {
          const transition = inferDefaultTransition("WORK");
          inbox.push({
            id: `work-${workId}-${event.timestamp}`,
            stage: "WORK",
            level: "info",
            workId,
            title: event.title?.trim() || workId,
            reason: truncateMessage(
              "WORK 실행 중입니다. 자동 승인과 별개로 작업이 끝나면 REVIEW 단계로 이동합니다.",
              110,
            ),
            updatedAt: event.timestamp,
            fromStage: transition?.fromStage,
            toStage: transition?.toStage,
            transitionKey: transition?.transitionKey,
            requiresUserApproval: false,
            hasRequiredStructuredFields: true,
          });
          continue;
        }

        if (actualStage !== null) {
          // Task moved to PLAN/COMPOUND or is done — skip stale BLOCKED entry
          continue;
        }

        // Task status not resolvable → treat as truly BLOCKED
        const rawReason = event.message || "승인 대기 상태입니다.";
        const hasRequiredStructuredFields = hasRequiredTransitionEventFields(event, {
          requireApprovalFlag: true,
        });
        const blockedTransition = resolveBlockedTransition(event);
        const requiresUserApproval = resolveBlockedRequiresUserApproval(
          event,
          blockedTransition,
        );

        inbox.push({
          id: `blocked-${workId}-${event.timestamp}`,
          stage: "BLOCKED",
          level: "critical",
          workId,
          title: event.title?.trim() || workId,
          reason: truncateMessage(rawReason, 110),
          rawReason,
          source: event.source?.trim() || undefined,
          updatedAt: event.timestamp,
          fromStage: blockedTransition?.fromStage,
          toStage: blockedTransition?.toStage,
          transitionKey: blockedTransition?.transitionKey,
          requiresUserApproval,
          hasRequiredStructuredFields,
        });
        continue;
      }

      if (normalizedStage === "PLAN") {
        const transition = inferDefaultTransition("PLAN");
        inbox.push({
          id: `plan-${workId}-${event.timestamp}`,
          stage: "PLAN",
          level: "attention",
          workId,
          title: event.title?.trim() || workId,
          reason: truncateMessage("PLAN 확정 여부를 확인하고 WORK 진입 승인 필요", 110),
          updatedAt: event.timestamp,
          fromStage: transition?.fromStage,
          toStage: transition?.toStage,
          transitionKey: transition?.transitionKey,
          requiresUserApproval: false,
          hasRequiredStructuredFields: true,
        });
        continue;
      }

      if (normalizedStage === "WORK") {
        const transition = inferDefaultTransition("WORK");
        inbox.push({
          id: `work-${workId}-${event.timestamp}`,
          stage: "WORK",
          level: "info",
          workId,
          title: event.title?.trim() || workId,
          reason: truncateMessage(
            "WORK 실행 중입니다. 자동 승인과 별개로 작업이 끝나면 REVIEW 단계로 이동합니다.",
            110,
          ),
          updatedAt: event.timestamp,
          fromStage: transition?.fromStage,
          toStage: transition?.toStage,
          transitionKey: transition?.transitionKey,
          requiresUserApproval: false,
          hasRequiredStructuredFields: true,
        });
        continue;
      }

      if (normalizedStage === "REVIEW") {
        const transition = inferDefaultTransition("REVIEW");
        inbox.push({
          id: `review-${workId}-${event.timestamp}`,
          stage: "REVIEW",
          level: "attention",
          workId,
          title: event.title?.trim() || workId,
          reason: truncateMessage("REVIEW 증빙 확인 후 승인 또는 재작업 지시 필요", 110),
          updatedAt: event.timestamp,
          fromStage: transition?.fromStage,
          toStage: transition?.toStage,
          transitionKey: transition?.transitionKey,
          requiresUserApproval: false,
          hasRequiredStructuredFields: true,
        });
      }
    }

    const priority: Record<StageInboxLevel, number> = {
      critical: 0,
      attention: 1,
      info: 2,
    };
    inbox.sort((a, b) => {
      const priorityDiff = priority[a.level] - priority[b.level];
      if (priorityDiff !== 0) {
        return priorityDiff;
      }

      return (
        Date.parse(b.updatedAt || "1970-01-01T00:00:00Z") -
        Date.parse(a.updatedAt || "1970-01-01T00:00:00Z")
      );
    });

    return {
      activeWorkId,
      activeTitle,
      activeStatus: resolvedActiveStatus,
      currentStage,
      isCycleCompleted,
      stageProgress: buildStageProgress(currentStage, {
        completed: isCycleCompleted,
      }),
      stageSummary:
        latestStageEvent?.message?.trim() ||
        (isCycleCompleted ? "CYCLE_END 승인까지 완료되었습니다." : ""),
      inbox: inbox.slice(0, 6),
    };
  }, [runtimeSnapshot]);
  const shouldShowAdvancedRecoveryWarning =
    runtimeStageContext.currentStage === "WORK" &&
    !runtimeStageContext.isCycleCompleted;
  const activeWorkIdForLock = runtimeStageContext.activeWorkId?.trim();
  const isAdvancedOptionLocked = runtimeStageContext.inbox.some((item) => {
    if (!isApprovalGateBlockedItem(item)) {
      return false;
    }
    if (!activeWorkIdForLock) {
      return true;
    }
    return item.workId.trim() === activeWorkIdForLock;
  });

  const latestCompletedWorkForFollowUp = useMemo(() => {
    const tasks = sortWorkTasksByLatest(
      runtimeSnapshot?.tasks ?? [],
      runtimeSnapshot?.events ?? [],
    );
    return tasks.find((task) => isCompletedTaskStatus(task.status)) ?? null;
  }, [runtimeSnapshot?.events, runtimeSnapshot?.tasks]);

  const followUpTargetWorkId =
    runtimeStageContext.activeWorkId ||
    (autoFollowUpEnabled ? latestCompletedWorkForFollowUp?.workId ?? "" : "");

  const compoundFollowUpQuery = useQuery({
    queryKey: [
      "runtime",
      "cycle-report-follow-up",
      normalizedWorkdir || "none",
      followUpTargetWorkId || "none",
    ],
    queryFn: () => getCycleReport(normalizedWorkdir, followUpTargetWorkId),
    enabled:
      !!normalizedWorkdir &&
      !!followUpTargetWorkId &&
      (autoFollowUpEnabled ||
        (runtimeStageContext.currentStage === "COMPOUND" &&
          !runtimeStageContext.isCycleCompleted)),
    staleTime: 5_000,
    refetchInterval:
      autoFollowUpEnabled ||
      (runtimeStageContext.currentStage === "COMPOUND" &&
        !runtimeStageContext.isCycleCompleted)
        ? 10_000
        : false,
  });

  const compoundFollowUpSuggestion = useMemo(() => {
    const report = compoundFollowUpQuery.data;
    if (!report?.followUpSuggested) {
      return null;
    }

    const directiveDraft = report.followUpDirectiveDraft?.trim() || "";
    if (!directiveDraft) {
      return null;
    }

    return {
      summary:
        report.followUpSummary?.trim() ||
        "COMPOUND 단계에서 후속 실행 항목이 감지되었습니다.",
      directiveDraft,
    };
  }, [compoundFollowUpQuery.data]);
  const canSubmitDirective =
    !!normalizedWorkdir && hasChiefTarget && !submitDirectiveMutation.isPending;
  const canApplyFollowUpDraft =
    !!compoundFollowUpSuggestion?.directiveDraft && canSubmitDirective;
  const canEnableAutoFollowUp =
    !!normalizedWorkdir &&
    hasChiefTarget &&
    !submitDirectiveMutation.isPending;
  const compoundFollowUpStatusText = (() => {
    if (autoFollowUpEnabled && autoFollowUpStopAfterCurrentRef.current) {
      return "자동 연쇄 실행 OFF 예약: 현재 진행 중인 실행이 끝나면 중지합니다.";
    }
    if (autoFollowUpEnabled && !hasChiefTarget) {
      return "자동 연쇄 실행을 위해 orchestrator 에이전트를 먼저 생성해 주세요.";
    }
    if (!followUpTargetWorkId) {
      return autoFollowUpEnabled
        ? "자동 연쇄 실행 ON: 후속 제안을 확인할 작업을 기다리는 중입니다."
        : "활성 작업이 없어 후속 제안을 대기 중입니다.";
    }
    if (compoundFollowUpQuery.isFetching) {
      return "후속 제안을 분석하고 있습니다...";
    }
    if (!compoundFollowUpSuggestion) {
      if (autoFollowUpEnabled) {
        return `자동 연쇄 실행 ON: ${followUpTargetWorkId} 후속 제안을 기다리는 중입니다.`;
      }
      if (runtimeStageContext.currentStage && runtimeStageContext.currentStage !== "COMPOUND") {
        return `현재 ${runtimeStageContext.currentStage} 단계입니다. COMPOUND 단계에서 후속 제안이 생성됩니다.`;
      }
      if (runtimeStageContext.isCycleCompleted) {
        return "사이클이 종료되어 후속 제안이 없습니다.";
      }
      return "현재 자동 생성된 후속 제안이 없습니다.";
    }
    return compoundFollowUpSuggestion.summary;
  })();

  const setAutoFollowUpEnabledForCurrentWorkdir = useCallback(
    (enabled: boolean) => {
      setAutoFollowUpEnabled(enabled);
      saveAutoFollowUpEnabled(normalizedWorkdir, enabled);
    },
    [normalizedWorkdir],
  );

  useEffect(() => {
    setAutoFollowUpEnabled(readAutoFollowUpEnabled(normalizedWorkdir));
    autoFollowUpSubmittedKeysRef.current.clear();
    autoFollowUpSubmittingRef.current = false;
    autoFollowUpRetryAfterMsRef.current = 0;
    autoFollowUpStopAfterCurrentRef.current = false;
  }, [normalizedWorkdir]);

  useEffect(() => {
    autoFollowUpSubmittedKeysRef.current.clear();
    autoFollowUpSubmittingRef.current = false;
    autoFollowUpRetryAfterMsRef.current = 0;
    autoFollowUpStopAfterCurrentRef.current = false;
  }, [followUpTargetWorkId]);

  useEffect(() => {
    if (!autoFollowUpEnabled) {
      return;
    }
    if (!normalizedWorkdir) {
      setAutoFollowUpEnabled(false);
      return;
    }
    if (autoFollowUpStopAfterCurrentRef.current) {
      if (!submitDirectiveMutation.isPending && !autoFollowUpSubmittingRef.current) {
        autoFollowUpStopAfterCurrentRef.current = false;
        autoFollowUpRetryAfterMsRef.current = 0;
        setAutoFollowUpEnabledForCurrentWorkdir(false);
        setDirectiveMessage("현재 진행 중인 후속 실행 완료 후 자동 연쇄 실행을 중지했습니다.");
      }
      return;
    }
    if (!hasChiefTarget) {
      return;
    }
    if (compoundFollowUpQuery.isFetching || !followUpTargetWorkId) {
      return;
    }
    if (!compoundFollowUpSuggestion) {
      return;
    }
    if (submitDirectiveMutation.isPending || autoFollowUpSubmittingRef.current) {
      return;
    }
    if (Date.now() < autoFollowUpRetryAfterMsRef.current) {
      return;
    }

    const submissionKey = [
      followUpTargetWorkId,
      compoundFollowUpSuggestion.directiveDraft,
    ].join("::");
    if (autoFollowUpSubmittedKeysRef.current.has(submissionKey)) {
      return;
    }

    autoFollowUpSubmittedKeysRef.current.add(submissionKey);
    autoFollowUpSubmittingRef.current = true;
    const activeWorkId = followUpTargetWorkId;
    void submitDirectiveMutation
      .mutateAsync(compoundFollowUpSuggestion.directiveDraft)
      .then((response) => {
        autoFollowUpRetryAfterMsRef.current = 0;
        setDirectiveMessage(
          `[자동 후속] ${activeWorkId} 후속 directive 등록 완료: ${response.directiveId}`,
        );
      })
      .catch((error) => {
        autoFollowUpSubmittedKeysRef.current.delete(submissionKey);
        const errorMessage = toUiErrorMessage(error, "directive 실행 오류");
        if (isAutoFollowUpNonRetryableError(errorMessage)) {
          autoFollowUpRetryAfterMsRef.current = 0;
          autoFollowUpStopAfterCurrentRef.current = false;
          setAutoFollowUpEnabledForCurrentWorkdir(false);
          setDirectiveMessage(
            `[자동 후속] 실행 실패: ${errorMessage} (비재시도 오류로 자동 연쇄 실행을 중지했습니다.)`,
          );
          return;
        }

        autoFollowUpRetryAfterMsRef.current = Date.now() + 10_000;
        setDirectiveMessage(`[자동 후속] 실행 실패: ${errorMessage} (10초 후 재시도)`);
      })
      .finally(() => {
        autoFollowUpSubmittingRef.current = false;
      });
  }, [
    autoFollowUpEnabled,
    normalizedWorkdir,
    hasChiefTarget,
    followUpTargetWorkId,
    compoundFollowUpSuggestion,
    compoundFollowUpQuery.isFetching,
    setAutoFollowUpEnabledForCurrentWorkdir,
    submitDirectiveMutation,
  ]);

  const workTasks: WorkTask[] = useMemo(
    () => sortWorkTasksByLatest(runtimeSnapshot?.tasks ?? [], runtimeSnapshot?.events ?? []),
    [runtimeSnapshot?.events, runtimeSnapshot?.tasks],
  );
  const completedWorkTasks = useMemo(
    () => workTasks.filter((task) => isCompletedTaskStatus(task.status)),
    [workTasks],
  );
  const hasMoreWorkTasks = workTasks.length > TASK_LIST_INITIAL_VISIBLE_COUNT;
  const hiddenWorkTaskCount = Math.max(0, workTasks.length - TASK_LIST_INITIAL_VISIBLE_COUNT);
  const visibleWorkTasks = useMemo(
    () =>
      isTaskListExpanded
        ? workTasks
        : workTasks.slice(0, TASK_LIST_INITIAL_VISIBLE_COUNT),
    [isTaskListExpanded, workTasks],
  );
  const completedTaskCount = completedWorkTasks.length;
  const inProgressTaskCount = workTasks.length - completedTaskCount;
  const currentSeenReportWorkIds = seenReportWorkIdsByWorkdir[normalizedWorkdir] ?? [];
  const unreadReportCount = useMemo(() => {
    const seenSet = new Set(currentSeenReportWorkIds);
    return completedWorkTasks.reduce((count, task) => {
      return seenSet.has(task.workId) ? count : count + 1;
    }, 0);
  }, [completedWorkTasks, currentSeenReportWorkIds]);
  const hasUnreadReports = unreadReportCount > 0;

  useEffect(() => {
    if (runtimeStageContext.currentStage) {
      setFocusedStage(runtimeStageContext.currentStage);
    }
  }, [runtimeStageContext.currentStage]);

  useEffect(() => {
    if (!hasMoreWorkTasks && isTaskListExpanded) {
      setIsTaskListExpanded(false);
    }
  }, [hasMoreWorkTasks, isTaskListExpanded]);

  useEffect(() => {
    if (!runtimeSnapshot) {
      setActiveExecutionMessage("");
      return;
    }

    const summary = summarizeActiveTask(runtimeSnapshot);
    if (!summary) {
      setActiveExecutionMessage("");
      return;
    }

    setActiveExecutionMessage(
      `실행 중: ${summary.workId} (${summary.status})${summary.title ? ` - ${summary.title}` : ""}`,
    );
  }, [runtimeSnapshot]);

  const focusedStageGuide = STAGE_GUIDES[focusedStage];
  const focusedStageTemplate = useMemo(
    () =>
      buildStageDirectiveTemplate(focusedStage, {
        workId: runtimeStageContext.activeWorkId,
        title: runtimeStageContext.activeTitle,
        status: runtimeStageContext.activeStatus,
      }),
    [
      focusedStage,
      runtimeStageContext.activeStatus,
      runtimeStageContext.activeTitle,
      runtimeStageContext.activeWorkId,
    ],
  );

  const liveAgentCount = agentsQuery.data?.length ?? summary.agentCount;

  return (
    <div style={{ position: "relative", width: "100%", height: "100vh", overflow: "hidden" }}>
      {/* 보고서 허브 모달 */}
      {isReportHubOpen && reportHubWorkdir && (
        <ReportsHubModal
          workdirs={reportWorkdirOptions}
          initialWorkdir={reportHubWorkdir}
          onClose={() => setIsReportHubOpen(false)}
          onWorkdirViewed={markReportWorkIdsAsSeen}
          onOpenReport={({ workdir: targetWorkdir, workId, title }) => {
            markReportWorkIdsAsSeen(targetWorkdir, [workId]);
            setIsReportHubOpen(false);
            setReportModalTask({
              workdir: targetWorkdir,
              workId,
              title,
            });
          }}
        />
      )}
      {/* 작업 완료 보고서 모달 */}
      {reportModalTask && (
        <WorkReportModal
          workId={reportModalTask.workId}
          workdir={reportModalTask.workdir}
          taskTitle={reportModalTask.title}
          refetchKey={reportRefetchKey}
          onClose={() => {
            const targetWorkdir = reportModalTask.workdir;
            setReportModalTask(null);
            setReportHubWorkdir(targetWorkdir);
            setIsReportHubOpen(true);
          }}
        />
      )}
      {/* 터미널 로그 모달 */}
      {isLogTerminalOpen && normalizedWorkdir && (
        <RuntimeLogTerminal
          workdir={normalizedWorkdir}
          onClose={() => setIsLogTerminalOpen(false)}
        />
      )}
      {/* Executive Summary Bar (상단 고정) */}
      <div
        style={{
          position: "fixed",
          top: "20px",
          left: "50%",
          transform: "translateX(-50%)", // 가로 중앙 정렬
          zIndex: 250,
          display: "flex",
          gap: "16px",
          padding: "12px 24px",
          background: "rgba(15, 23, 42, 0.85)",
          backdropFilter: "blur(20px)",
          borderRadius: "16px",
          border: "1px solid rgba(255, 255, 255, 0.08)",
          boxShadow: "0 10px 40px rgba(0, 0, 0, 0.3)",
        }}
      >
        <div style={{ display: "flex", flexDirection: "column" }}>
          <span style={{ fontSize: "10px", color: "var(--ac-ref-color-slate400)", textTransform: "uppercase", letterSpacing: "1px" }}>Active Agents</span>
          <span style={{ fontSize: "20px", fontWeight: "800", color: "var(--ac-ref-color-slate100)" }}>{liveAgentCount}</span>
        </div>
        <div style={{ width: "1px", background: "rgba(255, 255, 255, 0.1)", margin: "4px 0" }} />
        <div style={{ display: "flex", flexDirection: "column" }}>
          <span style={{ fontSize: "10px", color: "var(--ac-ref-color-slate400)", textTransform: "uppercase", letterSpacing: "1px" }}>Total Tasks</span>
          <span style={{ fontSize: "20px", fontWeight: "800", color: "var(--ac-ref-color-slate100)" }}>{summary.goalCount}</span>
        </div>
        <div style={{ width: "1px", background: "rgba(255, 255, 255, 0.1)", margin: "4px 0" }} />
        <div style={{ display: "flex", flexDirection: "column" }}>
          <span style={{ fontSize: "10px", color: "var(--ac-ref-color-slate400)", textTransform: "uppercase", letterSpacing: "1px" }}>Issues</span>
          <span style={{ fontSize: "20px", fontWeight: "800", color: "var(--ac-ref-color-red500)" }}>{summary.blockedGoalCount}</span>
        </div>
      </div>
      <section className="agent-activity-rail">
        <header className="agent-activity-rail-header">
          <div>
            <p>실시간 팀 브리핑</p>
            <h3>누가 지금 무엇을 하는지</h3>
          </div>
          <span>총 {executionStatusCounts.total}명</span>
        </header>
        <div className="agent-activity-rail-stats">
          <div>
            <span>진행 중</span>
            <strong>{executionStatusCounts.busy}</strong>
          </div>
          <div>
            <span>업데이트 중</span>
            <strong>{executionStatusCounts.active}</strong>
          </div>
          <div>
            <span>대기 중</span>
            <strong>{executionStatusCounts.idle}</strong>
          </div>
        </div>

        <div className="agent-activity-rail-list">
          {agentExecutionSnapshots.length === 0 ? (
            <p className="agent-activity-empty">에이전트가 시작되면 진행 상황이 여기에 표시됩니다.</p>
          ) : (
            agentExecutionSnapshots.map((snapshot) => {
              const agent = agentsQuery.data?.find((item) => item.id === snapshot.agentId);
              if (!agent) {
                return null;
              }

              return (
                <article key={`activity-${agent.id}`} className="agent-activity-card">
                  <div className="agent-activity-card-head">
                    <div>
                      <strong>{agent.displayName}</strong>
                      <span>{toFriendlyOrgLevelLabel(agent.orgLevel)} · {agent.roleName}</span>
                    </div>
                    <span
                      className="agent-activity-status"
                      style={{
                        borderColor: `${snapshot.statusColor}55`,
                        color: snapshot.statusColor,
                        background: `${snapshot.statusColor}1a`,
                      }}
                    >
                      {snapshot.statusLabel}
                    </span>
                  </div>
                  <p className="agent-activity-headline">{snapshot.headline}</p>
                  <p className="agent-activity-detail">{snapshot.detail}</p>
                  <p className="agent-activity-meta">
                    최근 업데이트: {snapshot.updatedAgo}
                  </p>
                  {snapshot.history.length > 0 ? (
                    <ul className="agent-activity-history">
                      {snapshot.history.slice(0, 3).map((event, index) => (
                        <li key={`${agent.id}-${event.timestamp}-${index}`}>
                          <span>{toFriendlyActivityHistoryLabel(event)}</span>
                          <p>{truncateMessage(toFriendlyActivityMemo(event), 68)}</p>
                        </li>
                      ))}
                    </ul>
                  ) : null}
                </article>
              );
            })
          )}
        </div>
      </section>

      <section className="team-capacity-panel ceo-command-center">
        {/* ── 헤더 ── */}
        <header className="ceo-cc-header">
          <div>
            <p className="ceo-cc-eyebrow">CEO Command Center</p>
            <h3 className="ceo-cc-title">지휘 본부</h3>
          </div>
          {(orgChartQuery.data?.groups ?? []).length > 1 && (
            <select
              className="ceo-cc-group-select"
              value={selectedGroupId}
              onChange={(event) => setSelectedChiefGroupId(event.target.value)}
            >
              {(orgChartQuery.data?.groups ?? []).map((group) => (
                <option key={group.groupId} value={group.groupId}>
                  {group.groupName}
                </option>
              ))}
            </select>
          )}
        </header>

        {/* ── 1. CEO 지시 (HERO) ── */}
        <form
          className="ceo-directive-hero"
          onSubmit={(event) => {
            event.preventDefault();
            const trimmed = directiveInstructionTrimmed;
            if (!trimmed || !normalizedWorkdir) return;
            if (!hasChiefTarget) {
              setDirectiveMessage("Directive 실행 전 orchestrator 에이전트를 최소 1명 생성해 주세요.");
              return;
            }
            if (isSimpleDirectiveMode) {
              if (!hasSimpleDraftReady || !simpleDirectiveDraft || !simpleDirectiveDraftEdit) {
                draftDirectiveMutation.mutate(trimmed);
                return;
              }
              if (!canSubmitSimpleDraft) {
                setDirectiveMessage("간단 모드 실행 전 초안 확인 체크를 완료해 주세요.");
                return;
              }
              const finalInstruction = buildDirectiveInstructionFromSimpleDraft(
                simpleDirectiveDraft.sourceInstruction,
                simpleDirectiveDraftEdit,
              );
              submitDirectiveMutation.mutate(finalInstruction);
              return;
            }
            submitDirectiveMutation.mutate(trimmed);
          }}
        >
          <div className="ceo-directive-mode-row">
            <button
              type="button"
              className={`ceo-directive-mode-button${isSimpleDirectiveMode ? " is-active" : ""}`}
              onClick={() => {
                setDirectiveInputMode("simple");
                setSimpleDirectiveDraft(null);
                setSimpleDirectiveDraftEdit(null);
                setSimpleDraftChecklist(EMPTY_SIMPLE_DRAFT_CHECKLIST);
              }}
            >
              간단 모드
            </button>
            <button
              type="button"
              className={`ceo-directive-mode-button${!isSimpleDirectiveMode ? " is-active" : ""}`}
              onClick={() => {
                setDirectiveInputMode("advanced");
                setSimpleDirectiveDraft(null);
                setSimpleDirectiveDraftEdit(null);
                setSimpleDraftChecklist(EMPTY_SIMPLE_DRAFT_CHECKLIST);
              }}
            >
              고급 모드
            </button>
          </div>
          {/* Phase 25: Next Directive Suggestion — 최근 실패 에피소드 기반 제안 */}
          {nextDirectiveSuggestion?.hasSuggestion && (
            <div
              style={{
                borderRadius: "8px",
                border: "1px solid rgba(251, 191, 36, 0.35)",
                background: "rgba(251, 191, 36, 0.07)",
                padding: "7px 10px",
                marginBottom: "8px",
                display: "flex",
                alignItems: "flex-start",
                gap: "7px",
              }}
            >
              <span style={{ fontSize: "13px", flexShrink: 0 }}>💡</span>
              <div style={{ flex: 1, minWidth: 0 }}>
                <div
                  style={{
                    fontSize: "10px",
                    color: "#fbbf24",
                    marginBottom: "2px",
                    fontWeight: 600,
                  }}
                >
                  AI 제안 (이전 실패 기반)
                </div>
                <div
                  style={{
                    fontSize: "11px",
                    color: "#e2e8f0",
                    wordBreak: "break-word",
                    lineHeight: 1.4,
                  }}
                >
                  {nextDirectiveSuggestion.suggestedNextDirective}
                </div>
                {nextDirectiveSuggestion.suggestedNextDirective && (
                  <button
                    type="button"
                    onClick={() => {
                      setDirectiveInstruction(
                        nextDirectiveSuggestion.suggestedNextDirective ?? "",
                      );
                    }}
                    style={{
                      marginTop: "5px",
                      fontSize: "10px",
                      padding: "2px 8px",
                      borderRadius: "4px",
                      border: "1px solid rgba(251, 191, 36, 0.4)",
                      background: "transparent",
                      color: "#fbbf24",
                      cursor: "pointer",
                    }}
                  >
                    지시창에 적용
                  </button>
                )}
              </div>
            </div>
          )}
          <label htmlFor="ceo-directive-input" className="ceo-directive-label">
            {isSimpleDirectiveMode ? "지시 내리기 (자연어)" : "지시 내리기 (고급)"}
          </label>
          <textarea
            id="ceo-directive-input"
            className="ceo-directive-textarea"
            value={directiveInstruction}
            onChange={(event) => {
              const nextInstruction = event.target.value;
              setDirectiveInstruction(nextInstruction);
              if (
                simpleDirectiveDraft &&
                simpleDirectiveDraft.sourceInstruction.trim() !== nextInstruction.trim()
              ) {
                setSimpleDirectiveDraft(null);
                setSimpleDirectiveDraftEdit(null);
                setSimpleDraftChecklist(EMPTY_SIMPLE_DRAFT_CHECKLIST);
              }
            }}
            placeholder={isSimpleDirectiveMode
              ? `예시) 결제 이탈률을 낮추기 위해 대시보드/백엔드 결제 흐름을 개선해줘.
핵심 목표만 자연어로 작성하면 서버가 scope/검증 명령 초안을 자동 생성합니다.`
              : `[WORK] 결제 이탈률 개선
- workId: new-work
- 수정 대상 파일 경로(필수): web/src/..., mcp-server/src/...
- 테스트/검증 명령(필수): npm -C web run -s typecheck, cargo test -q -p mcp-server
- 목표/DoD: 전환율 +20%, 회귀 0건`}
            rows={3}
          />
          <div className="ceo-directive-row">
            <select
              className="ceo-pill-select"
              value={directivePriority}
              onChange={(event) => setDirectivePriority(event.target.value as "low" | "medium" | "high")}
            >
              <option value="high">🔴 긴급</option>
              <option value="medium">🟡 보통</option>
              <option value="low">🟢 일반</option>
            </select>
            <select
              className="ceo-pill-select"
              value={directiveRiskLevel}
              onChange={(event) => setDirectiveRiskLevel(event.target.value as RuntimeRiskLevel)}
            >
              <option value="low">위험 낮음</option>
              <option value="unknown">위험 미확인</option>
              <option value="high">위험 높음</option>
            </select>
            <button
              type="submit"
              className="ceo-directive-submit"
              disabled={
                submitDirectiveMutation.isPending ||
                draftDirectiveMutation.isPending ||
                !normalizedWorkdir ||
                !hasChiefTarget ||
                (isSimpleDirectiveMode && hasSimpleDraftReady && !canSubmitSimpleDraft)
              }
            >
              {submitDirectiveMutation.isPending
                ? "실행 중..."
                : draftDirectiveMutation.isPending
                  ? "초안 생성 중..."
                  : isSimpleDirectiveMode
                    ? hasSimpleDraftReady
                      ? "▶ 초안 확인 후 실행"
                      : "초안 생성"
                    : "▶ 지시 실행"}
            </button>
          </div>
          {isSimpleDirectiveMode && simpleDirectiveDraft && simpleDirectiveDraftEdit && (
            <section className="ceo-simple-draft-preview">
              <p className="ceo-feedback-meta">자동 생성 초안 (수정 가능)</p>
              <label className="ceo-simple-draft-label" htmlFor="ceo-simple-goal">
                Goal
              </label>
              <input
                id="ceo-simple-goal"
                className="ceo-simple-draft-input"
                value={simpleDirectiveDraftEdit.goal}
                onChange={(event) =>
                  {
                    setSimpleDraftChecklist(EMPTY_SIMPLE_DRAFT_CHECKLIST);
                    setSimpleDirectiveDraftEdit((previous) =>
                      previous
                        ? { ...previous, goal: event.target.value }
                        : previous,
                    );
                  }
                }
                placeholder="이번 지시의 핵심 목표"
              />
              <label className="ceo-simple-draft-label" htmlFor="ceo-simple-scope">
                Scope (한 줄 1개)
              </label>
              <textarea
                id="ceo-simple-scope"
                className="ceo-simple-draft-textarea"
                rows={3}
                value={simpleDirectiveDraftEdit.targetFilesText}
                onChange={(event) =>
                  {
                    setSimpleDraftChecklist(EMPTY_SIMPLE_DRAFT_CHECKLIST);
                    setSimpleDirectiveDraftEdit((previous) =>
                      previous
                        ? { ...previous, targetFilesText: event.target.value }
                        : previous,
                    );
                  }
                }
              />
              <label className="ceo-simple-draft-label" htmlFor="ceo-simple-verify">
                Verification Commands (한 줄 1개)
              </label>
              <textarea
                id="ceo-simple-verify"
                className="ceo-simple-draft-textarea"
                rows={3}
                value={simpleDirectiveDraftEdit.verificationCommandsText}
                onChange={(event) =>
                  {
                    setSimpleDraftChecklist(EMPTY_SIMPLE_DRAFT_CHECKLIST);
                    setSimpleDirectiveDraftEdit((previous) =>
                      previous
                        ? { ...previous, verificationCommandsText: event.target.value }
                        : previous,
                    );
                  }
                }
              />
              <label className="ceo-simple-draft-label" htmlFor="ceo-simple-non-goals">
                Non-Goals (한 줄 1개)
              </label>
              <textarea
                id="ceo-simple-non-goals"
                className="ceo-simple-draft-textarea"
                rows={3}
                value={simpleDirectiveDraftEdit.nonGoalsText}
                onChange={(event) =>
                  {
                    setSimpleDraftChecklist(EMPTY_SIMPLE_DRAFT_CHECKLIST);
                    setSimpleDirectiveDraftEdit((previous) =>
                      previous
                        ? { ...previous, nonGoalsText: event.target.value }
                        : previous,
                    );
                  }
                }
              />
              <p className="ceo-feedback-meta">
                {simpleDirectiveDraft.previewSummary ??
                  `예상 소요 ${simpleDirectiveDraft.estimatedMinutes ?? "-"}분 · 수정 범위 ${simpleDirectiveDraft.targetFiles.length}개 · 검증 명령 ${simpleDirectiveDraft.verificationCommands.length}개`}
              </p>
              {/* Phase 18: Directive Complexity Estimate */}
              {simpleDirectiveDraft.estimatedCycles != null && (
                <div
                  style={{
                    display: "flex",
                    gap: "8px",
                    alignItems: "center",
                    padding: "5px 8px",
                    borderRadius: "6px",
                    background: "#0f172a",
                    fontSize: "11px",
                    color: "#94a3b8",
                  }}
                >
                  <span>🔍 유사 사례 {simpleDirectiveDraft.similarEpisodesCount}건</span>
                  <span style={{ color: "#64748b" }}>·</span>
                  <span>
                    예상 사이클{" "}
                    <span
                      style={{
                        fontWeight: 700,
                        color:
                          (simpleDirectiveDraft.estimatedCycles ?? 1) <= 1
                            ? "#34d399"
                            : (simpleDirectiveDraft.estimatedCycles ?? 1) <= 2
                            ? "#fbbf24"
                            : "#f87171",
                      }}
                    >
                      {simpleDirectiveDraft.estimatedCycles}회
                    </span>
                  </span>
                  {simpleDirectiveDraft.similarFailureRate != null && (
                    <>
                      <span style={{ color: "#64748b" }}>·</span>
                      <span>
                        유사 사례 실패율{" "}
                        <span
                          style={{
                            fontWeight: 600,
                            color:
                              simpleDirectiveDraft.similarFailureRate > 0.5
                                ? "#f87171"
                                : simpleDirectiveDraft.similarFailureRate > 0.2
                                ? "#fbbf24"
                                : "#34d399",
                          }}
                        >
                          {(simpleDirectiveDraft.similarFailureRate * 100).toFixed(0)}%
                        </span>
                      </span>
                    </>
                  )}
                </div>
              )}
              <label
                className="ceo-simple-draft-label"
                style={{ display: "flex", gap: "8px", alignItems: "center" }}
              >
                <input
                  type="checkbox"
                  checked={simpleDraftChecklist.scopeReviewed}
                  onChange={(event) =>
                    setSimpleDraftChecklist((previous) => ({
                      ...previous,
                      scopeReviewed: event.target.checked,
                    }))
                  }
                />
                {(simpleDirectiveDraft.checklistItems && simpleDirectiveDraft.checklistItems[0]) ||
                  "Scope(targetFiles) 경로를 확인했습니다."}
              </label>
              <label
                className="ceo-simple-draft-label"
                style={{ display: "flex", gap: "8px", alignItems: "center" }}
              >
                <input
                  type="checkbox"
                  checked={simpleDraftChecklist.verificationReviewed}
                  onChange={(event) =>
                    setSimpleDraftChecklist((previous) => ({
                      ...previous,
                      verificationReviewed: event.target.checked,
                    }))
                  }
                />
                {(simpleDirectiveDraft.checklistItems && simpleDirectiveDraft.checklistItems[1]) ||
                  "Verification commands를 실행 가능한 명령으로 확인했습니다."}
              </label>
              {simpleDirectiveDraft.notices && simpleDirectiveDraft.notices.length > 0 && (
                <p className="ceo-feedback-meta">
                  자동 보강: {simpleDirectiveDraft.notices.join(" / ")}
                </p>
              )}
              <div className="ceo-simple-draft-actions">
                <button
                  type="button"
                  className="ceo-simple-draft-regen"
                  onClick={() => {
                    if (!directiveInstructionTrimmed) {
                      return;
                    }
                    setSimpleDraftChecklist(EMPTY_SIMPLE_DRAFT_CHECKLIST);
                    draftDirectiveMutation.mutate(directiveInstructionTrimmed);
                  }}
                  disabled={draftDirectiveMutation.isPending || !directiveInstructionTrimmed}
                >
                  초안 다시 생성
                </button>
              </div>
            </section>
          )}
          {directiveMessage && <p className="ceo-feedback-msg">{directiveMessage}</p>}
          {/* Phase 54: Complexity warning shown as amber alert */}
          {directiveComplexityWarning && (
            <p className="ceo-feedback-warn">[복잡도 경고] {directiveComplexityWarning}</p>
          )}
          {activeExecutionMessage && <p className="ceo-feedback-meta">{activeExecutionMessage}</p>}
          {/* Phase 57: Runtime-level Pause / Resume */}
          {normalizedWorkdir && (
            <div className="ceo-runtime-pause-row" style={{ display: "flex", gap: "8px", marginTop: "6px" }}>
              <button
                type="button"
                className="ceo-action-btn"
                disabled={runtimePaused || pauseRuntimeMutation.isPending || !normalizedWorkdir}
                onClick={() => pauseRuntimeMutation.mutate()}
                title="런타임 루프를 일시정지합니다 (진행 중인 CLI 실행은 완료됩니다)"
              >
                ⏸ 일시정지
              </button>
              <button
                type="button"
                className="ceo-action-btn"
                disabled={!runtimePaused || resumeRuntimeMutation.isPending || !normalizedWorkdir}
                onClick={() => resumeRuntimeMutation.mutate()}
                title="일시정지된 런타임 루프를 재개합니다"
              >
                ▶ 재개
              </button>
              {runtimePaused && (
                <span style={{ color: "#f59e0b", fontSize: "12px", alignSelf: "center" }}>
                  ⏸ 런타임 일시정지 중
                </span>
              )}
            </div>
          )}
          {!hasChiefTarget && (
            <p className="ceo-feedback-warn">
              orchestrator 에이전트가 없습니다. 사이드바에서 에이전트를 먼저 생성해 주세요.
            </p>
          )}
        </form>

        {/* ── 2. 현황 요약 KPI ── */}
        <div className="ceo-kpi-row">
          <div className="ceo-kpi-item">
            <span>진행 중</span>
            <strong style={{ color: inProgressTaskCount > 0 ? "#38bdf8" : "#94a3b8" }}>
              {inProgressTaskCount}
            </strong>
          </div>
          <div className="ceo-kpi-divider" />
          <div className="ceo-kpi-item">
            <span>승인 대기</span>
            <strong style={{ color: runtimeStageContext.inbox.length > 0 ? "#fb923c" : "#94a3b8" }}>
              {runtimeStageContext.inbox.length}
            </strong>
          </div>
          <div className="ceo-kpi-divider" />
          <div className="ceo-kpi-item">
            <span>완료</span>
            <strong style={{ color: completedTaskCount > 0 ? "#4ade80" : "#94a3b8" }}>
              {completedTaskCount}
            </strong>
          </div>
          <div className="ceo-kpi-divider" />
          <div className="ceo-kpi-item">
            <span>컨텍스트 경고</span>
            <strong style={{ color: contextWarnings.length > 0 ? "#f59e0b" : "#94a3b8" }}>
              {contextWarnings.length}
            </strong>
          </div>
        </div>

        <section
          style={{
            marginTop: "10px",
            padding: "10px 12px",
            borderRadius: "12px",
            border: "1px solid rgba(148, 163, 184, 0.28)",
            background: "rgba(15, 23, 42, 0.35)",
          }}
        >
          <div
            style={{
              display: "flex",
              justifyContent: "space-between",
              alignItems: "center",
              marginBottom: "8px",
            }}
          >
            <strong style={{ fontSize: "12px", color: "#e2e8f0" }}>
              Stage Input Tokens (p50/p95)
            </strong>
            <span style={{ fontSize: "11px", color: "#94a3b8" }}>
              {stageInputTokenSummaries.length > 0
                ? `samples=${stageInputTokenSummaries.reduce((sum, item) => sum + item.samples, 0)}`
                : "수집 대기"}
            </span>
          </div>
          {stageInputTokenSummaries.length === 0 ? (
            <p className="ceo-feedback-meta" style={{ margin: 0 }}>
              자동 실행 후 metrics에서 stage별 입력 토큰이 집계됩니다.
            </p>
          ) : (
            <div style={{ display: "flex", flexWrap: "wrap", gap: "8px" }}>
              {stageInputTokenSummaries.map((item) => (
                <article
                  key={item.stage}
                  style={{
                    minWidth: "140px",
                    flex: "1 1 140px",
                    borderRadius: "10px",
                    border: "1px solid rgba(148, 163, 184, 0.18)",
                    background: "rgba(15, 23, 42, 0.5)",
                    padding: "8px 10px",
                  }}
                >
                  <div style={{ fontSize: "11px", color: "#94a3b8" }}>{item.stage}</div>
                  <div style={{ fontSize: "14px", color: "#38bdf8", fontWeight: 700 }}>
                    {item.p50InputTokens}/{item.p95InputTokens}
                  </div>
                  <div style={{ fontSize: "10px", color: "#a5b4fc" }}>
                    n={item.samples}, latest={item.latestInputTokens}
                  </div>
                </article>
              ))}
            </div>
          )}
          {contextWarnings.length > 0 && (
            <div
              style={{
                marginTop: "10px",
                padding: "10px 12px",
                borderRadius: "10px",
                border: "1px solid rgba(245, 158, 11, 0.38)",
                background: "rgba(120, 53, 15, 0.22)",
              }}
            >
              <div style={{ fontSize: "12px", color: "#fbbf24", fontWeight: 700 }}>
                Context Degraded Warning
              </div>
              <div style={{ fontSize: "11px", color: "#fde68a", marginTop: "4px" }}>
                최근 경고 {contextWarnings.length}건
                {latestContextWarning
                  ? ` · stage=${latestContextWarning.stage || "unknown"} · agent=${latestContextWarning.agent || "unknown"}`
                  : ""}
              </div>
              {latestContextWarning && latestContextWarning.reasons.length > 0 && (
                <ul style={{ margin: "8px 0 0", paddingLeft: "18px", color: "#fde68a", fontSize: "11px" }}>
                  {latestContextWarning.reasons.slice(0, 3).map((reason, index) => (
                    <li key={`context-warning-reason-${index}`}>{reason}</li>
                  ))}
                </ul>
              )}
            </div>
          )}
          <div
            style={{
              marginTop: "10px",
              paddingTop: "10px",
              borderTop: "1px solid rgba(148, 163, 184, 0.18)",
            }}
          >
            <div
              style={{
                display: "flex",
                justifyContent: "space-between",
                alignItems: "center",
                marginBottom: "8px",
              }}
            >
              <strong style={{ fontSize: "12px", color: "#e2e8f0" }}>
                Stage Token Calibration (scale p50/p95/latest)
              </strong>
              <span style={{ fontSize: "11px", color: "#94a3b8" }}>
                {stageTokenCalibrationSummaries.length > 0
                  ? `samples=${stageTokenCalibrationSummaries.reduce((sum, item) => sum + item.samples, 0)}`
                  : "수집 대기"}
              </span>
            </div>
            {stageTokenCalibrationSummaries.length === 0 ? (
              <p className="ceo-feedback-meta" style={{ margin: 0 }}>
                provider usage 토큰이 수집되면 stage별 보정 계수(p50/p95/latest)가 표시됩니다.
              </p>
            ) : (
              <div style={{ display: "flex", flexWrap: "wrap", gap: "8px" }}>
                {stageTokenCalibrationSummaries.map((item) => (
                  <article
                    key={`calibration-${item.stage}`}
                    style={{
                      minWidth: "180px",
                      flex: "1 1 180px",
                      borderRadius: "10px",
                      border: "1px solid rgba(148, 163, 184, 0.18)",
                      background: "rgba(15, 23, 42, 0.5)",
                      padding: "8px 10px",
                    }}
                  >
                    <div style={{ fontSize: "11px", color: "#94a3b8" }}>{item.stage}</div>
                    <div style={{ fontSize: "14px", color: "#22d3ee", fontWeight: 700 }}>
                      {item.p50Scale.toFixed(2)}/{item.p95Scale.toFixed(2)}/{item.latestScale.toFixed(2)}
                    </div>
                    <div style={{ fontSize: "10px", color: "#a5b4fc" }}>
                      n={item.samples}, avg|err|={item.avgAbsErrorTokens.toFixed(1)}
                    </div>
                  </article>
                ))}
              </div>
            )}
          </div>
          <div
            style={{
              marginTop: "10px",
              paddingTop: "10px",
              borderTop: "1px solid rgba(148, 163, 184, 0.18)",
            }}
          >
            <div
              style={{
                display: "flex",
                justifyContent: "space-between",
                alignItems: "center",
                marginBottom: "8px",
              }}
            >
                <strong style={{ fontSize: "12px", color: "#e2e8f0" }}>
                  Member Score Auto-Tuning
                </strong>
                <div style={{ display: "flex", alignItems: "center", gap: "6px", flexWrap: "wrap" }}>
                  <span style={{ fontSize: "11px", color: "#94a3b8" }}>
                    {memberScoreTuning
                      ? `samples=${memberScoreTuning.sampleCount} · confidence=${memberScoreTuning.confidence}`
                      : "수집 대기"}
                  </span>
                  {memberScoreTuning && (
                    <>
                      <button
                        type="button"
                        className="ceo-compound-suggest-btn"
                        disabled={previewMemberScorePolicyMutation.isPending || !normalizedWorkdir}
                        onClick={() =>
                          previewMemberScorePolicyMutation.mutate(memberScoreTuning.recommended)
                        }
                      >
                        {previewMemberScorePolicyMutation.isPending ? "드라이런 중..." : "드라이런"}
                      </button>
                      <button
                        type="button"
                        className="ceo-compound-suggest-btn"
                        disabled={approveMemberScorePolicyMutation.isPending || !normalizedWorkdir}
                        onClick={() =>
                          approveMemberScorePolicyMutation.mutate(memberScoreTuning.recommended)
                        }
                      >
                        {approveMemberScorePolicyMutation.isPending ? "승인 중..." : "승인"}
                      </button>
                      <button
                        type="button"
                        className="ceo-compound-suggest-btn"
                        disabled={
                          applyMemberScorePolicyMutation.isPending ||
                          !normalizedWorkdir ||
                          !memberScorePolicyApproveResult?.approvalId
                        }
                        onClick={() =>
                          applyMemberScorePolicyMutation.mutate({
                            policy: memberScoreTuning.recommended,
                            approvalId: memberScorePolicyApproveResult?.approvalId,
                          })
                        }
                      >
                        {applyMemberScorePolicyMutation.isPending ? "적용 중..." : "적용"}
                      </button>
                      <button
                        type="button"
                        className="ceo-compound-suggest-btn"
                        disabled={rollbackMemberScorePolicyMutation.isPending || !normalizedWorkdir}
                        onClick={() => rollbackMemberScorePolicyMutation.mutate("dashboard one-click")}
                      >
                        {rollbackMemberScorePolicyMutation.isPending ? "롤백 중..." : "롤백"}
                      </button>
                    </>
                  )}
                </div>
            </div>
            {!memberScoreTuning ? (
              <p className="ceo-feedback-meta" style={{ margin: 0 }}>
                WORK 성공/차단 메트릭이 쌓이면 member scoring 가중치 추천이 표시됩니다.
              </p>
            ) : (
              <div style={{ display: "grid", gap: "6px" }}>
                <p className="ceo-feedback-meta" style={{ margin: 0 }}>
                  blockedRate={memberScoreTuning.blockedRate.toFixed(2)} · accuracy=
                  {memberScoreTuning.avgFileAccuracy.toFixed(2)} · reworkRate=
                  {memberScoreTuning.reworkRate.toFixed(2)}
                </p>
                <p style={{ margin: 0, fontSize: "11px", color: "#cbd5e1" }}>
                  {memberScoreTuning.recommendationReason}
                </p>
                <p style={{ margin: 0, fontSize: "11px", color: "#93c5fd" }}>
                  recommended: backendMatch={memberScoreTuning.recommended.backendMatchBonus}, ragMatch=
                  {memberScoreTuning.recommended.ragMatchBonus}, frontendMatch=
                  {memberScoreTuning.recommended.frontendMatchBonus}, qualityMatch=
                  {memberScoreTuning.recommended.qualityMatchBonus}, highRisk=
                  {memberScoreTuning.recommended.highRiskBonus}
                </p>
                <p style={{ margin: 0, fontSize: "11px", color: "#a5b4fc" }}>
                  current Δ(recommended)={memberScoreRecommendationDistance}
                </p>
                {memberScorePolicyPreviewResult && (
                  <p style={{ margin: 0, fontSize: "11px", color: "#67e8f9" }}>
                    last preview Δ: {memberScorePolicyPreviewResult.recommendationDistanceBefore} →
                    {memberScorePolicyPreviewResult.recommendationDistanceAfter}
                  </p>
                )}
                {memberScorePolicyApproveResult && (
                  <p style={{ margin: 0, fontSize: "11px", color: "#7dd3fc" }}>
                    approvalId={memberScorePolicyApproveResult.approvalId} (exp{" "}
                    {memberScorePolicyApproveResult.approvalExpiresAt})
                  </p>
                )}
                {memberScorePolicyApplyResult && (
                  <p style={{ margin: 0, fontSize: "11px", color: "#22d3ee" }}>
                    last apply Δ: {memberScorePolicyApplyResult.recommendationDistanceBefore} →
                    {memberScorePolicyApplyResult.recommendationDistanceAfter}
                  </p>
                )}
                {memberScorePolicyRollbackResult && (
                  <p style={{ margin: 0, fontSize: "11px", color: "#5eead4" }}>
                    last rollback Δ: {memberScorePolicyRollbackResult.recommendationDistanceBefore} →
                    {memberScorePolicyRollbackResult.recommendationDistanceAfter}
                  </p>
                )}
              </div>
            )}
          </div>

          {/* ── Experience Analytics ── */}
          <div
            style={{
              marginTop: "10px",
              paddingTop: "10px",
              borderTop: "1px solid rgba(148, 163, 184, 0.18)",
            }}
          >
            <div
              style={{
                display: "flex",
                justifyContent: "space-between",
                alignItems: "center",
                marginBottom: "8px",
              }}
            >
              <strong style={{ fontSize: "12px", color: "#e2e8f0" }}>
                Experience Analytics
              </strong>
              <span style={{ fontSize: "11px", color: "#94a3b8" }}>
                {experienceStats
                  ? `총 ${experienceStats.totalEpisodes}개 에피소드`
                  : "수집 대기"}
              </span>
            </div>
            {!experienceStats || experienceStats.totalEpisodes === 0 ? (
              <p className="ceo-feedback-meta" style={{ margin: 0 }}>
                사이클 완료 후 경험 데이터가 쌓이면 통계가 표시됩니다.
              </p>
            ) : (
              <div style={{ display: "grid", gap: "8px" }}>
                {/* Phase 10: 연속 실패 경보 배너 */}
                {experienceStats.consecutiveFailures >= 3 && (
                  <div
                    style={{
                      borderRadius: "8px",
                      border: "1px solid rgba(248, 113, 113, 0.4)",
                      background: "rgba(127, 29, 29, 0.3)",
                      padding: "8px 12px",
                      display: "flex",
                      alignItems: "flex-start",
                      gap: "8px",
                    }}
                  >
                    <span style={{ fontSize: "14px", flexShrink: 0 }}>⚠️</span>
                    <div>
                      <div style={{ fontSize: "12px", color: "#fca5a5", fontWeight: 600 }}>
                        연속 {experienceStats.consecutiveFailures}회 실패
                      </div>
                      <div style={{ fontSize: "11px", color: "#fca5a5", opacity: 0.85 }}>
                        {experienceStats.mostFrequentFailureKind
                          ? `주요 실패 유형: ${experienceStats.mostFrequentFailureKind} — PLAN 단계에서 개선 방향을 검토하세요.`
                          : "PLAN 단계에서 개선 방향을 검토하세요."}
                      </div>
                    </div>
                  </div>
                )}
                <div style={{ display: "flex", gap: "8px", flexWrap: "wrap" }}>
                  <article
                    style={{
                      minWidth: "120px",
                      flex: "1 1 120px",
                      borderRadius: "10px",
                      border: "1px solid rgba(148, 163, 184, 0.18)",
                      background: "rgba(15, 23, 42, 0.5)",
                      padding: "8px 10px",
                    }}
                  >
                    <div style={{ fontSize: "11px", color: "#94a3b8" }}>평균 파일 정확도</div>
                    <div style={{ fontSize: "14px", color: "#34d399", fontWeight: 700 }}>
                      {experienceStats.avgFileAccuracy != null
                        ? `${(experienceStats.avgFileAccuracy * 100).toFixed(1)}%`
                        : "—"}
                    </div>
                  </article>
                  {/* Phase 54: REVIEW 달성률 카드 */}
                  {experienceStats.avgReviewCompletionPct != null && (
                    <article
                      style={{
                        minWidth: "120px",
                        flex: "1 1 120px",
                        borderRadius: "10px",
                        border: "1px solid rgba(148, 163, 184, 0.18)",
                        background: "rgba(15, 23, 42, 0.5)",
                        padding: "8px 10px",
                      }}
                    >
                      <div style={{ fontSize: "11px", color: "#94a3b8" }}>평균 REVIEW 달성률</div>
                      <div
                        style={{
                          fontSize: "14px",
                          fontWeight: 700,
                          color:
                            experienceStats.avgReviewCompletionPct >= 80
                              ? "#34d399"
                              : experienceStats.avgReviewCompletionPct >= 50
                                ? "#fbbf24"
                                : "#f87171",
                        }}
                      >
                        {experienceStats.avgReviewCompletionPct.toFixed(1)}%
                      </div>
                    </article>
                  )}
                  {/* Phase 13: 성공률 트렌드 카드 */}
                  <article
                    style={{
                      minWidth: "140px",
                      flex: "1 1 140px",
                      borderRadius: "10px",
                      border: "1px solid rgba(148, 163, 184, 0.18)",
                      background: "rgba(15, 23, 42, 0.5)",
                      padding: "8px 10px",
                    }}
                  >
                    <div style={{ fontSize: "11px", color: "#94a3b8", marginBottom: "4px" }}>
                      성공률 트렌드
                    </div>
                    <div style={{ display: "flex", alignItems: "baseline", gap: "6px" }}>
                      <span style={{ fontSize: "14px", fontWeight: 700, color: "#e2e8f0" }}>
                        {(experienceStats.successRateAll * 100).toFixed(0)}%
                      </span>
                      <span style={{ fontSize: "10px", color: "#64748b" }}>전체</span>
                      {experienceStats.successRate7d != null && (() => {
                        const diff = experienceStats.successRate7d - experienceStats.successRateAll;
                        const improving = diff > 0.05;
                        const degrading = diff < -0.05;
                        const arrow = improving ? "↑" : degrading ? "↓" : "→";
                        const color = improving ? "#34d399" : degrading ? "#f87171" : "#94a3b8";
                        return (
                          <span style={{ fontSize: "12px", fontWeight: 600, color }}>
                            {arrow} {(experienceStats.successRate7d * 100).toFixed(0)}%
                            <span style={{ fontSize: "10px", fontWeight: 400, color: "#64748b" }}> 7d</span>
                          </span>
                        );
                      })()}
                    </div>
                    <div style={{ fontSize: "10px", color: "#64748b", marginTop: "2px" }}>
                      실패 {experienceStats.totalFailures}건 / 총 {experienceStats.totalEpisodes}건
                    </div>
                  </article>
                  <article
                    style={{
                      minWidth: "160px",
                      flex: "2 1 160px",
                      borderRadius: "10px",
                      border: "1px solid rgba(148, 163, 184, 0.18)",
                      background: "rgba(15, 23, 42, 0.5)",
                      padding: "8px 10px",
                    }}
                  >
                    <div style={{ fontSize: "11px", color: "#94a3b8", marginBottom: "4px" }}>
                      최근 정확도 트렌드
                    </div>
                    <div style={{ display: "flex", gap: "3px", alignItems: "flex-end", height: "24px" }}>
                      {experienceStats.recentAccuracyTrend.length === 0 ? (
                        <span style={{ fontSize: "11px", color: "#64748b" }}>데이터 없음</span>
                      ) : (
                        experienceStats.recentAccuracyTrend.map((val, i) => (
                          <div
                            key={`trend-${i}`}
                            title={`${(val * 100).toFixed(1)}%`}
                            style={{
                              width: "10px",
                              height: `${Math.max(4, Math.round(val * 24))}px`,
                              borderRadius: "2px",
                              background: val >= 0.8 ? "#34d399" : val >= 0.5 ? "#fbbf24" : "#f87171",
                            }}
                          />
                        ))
                      )}
                    </div>
                  </article>
                </div>
                {experienceStats.topInsights.length > 0 && (
                  <div
                    style={{
                      borderRadius: "10px",
                      border: "1px solid rgba(148, 163, 184, 0.18)",
                      background: "rgba(15, 23, 42, 0.5)",
                      padding: "8px 10px",
                    }}
                  >
                    <div style={{ fontSize: "11px", color: "#94a3b8", marginBottom: "4px" }}>
                      자주 등장하는 교훈 (Top {experienceStats.topInsights.length})
                    </div>
                    <ul style={{ margin: 0, paddingLeft: "16px", color: "#a5b4fc", fontSize: "11px" }}>
                      {experienceStats.topInsights.map((insight, i) => (
                        <li key={`insight-${i}`} style={{ marginBottom: "2px" }}>{insight}</li>
                      ))}
                    </ul>
                  </div>
                )}
                <div
                  style={{
                    borderRadius: "10px",
                    border: "1px solid rgba(148, 163, 184, 0.18)",
                    background: "rgba(15, 23, 42, 0.5)",
                    padding: "8px 10px",
                  }}
                >
                  <div style={{ fontSize: "11px", color: "#94a3b8", marginBottom: "6px" }}>
                    최근 에피소드
                  </div>
                  <div style={{ display: "grid", gap: "4px" }}>
                    {experienceStats.recentEpisodes.slice(0, 5).map((ep) => (
                      <div
                        key={ep.workId}
                        style={{
                          display: "flex",
                          justifyContent: "space-between",
                          alignItems: "center",
                          fontSize: "11px",
                          color: "#cbd5e1",
                        }}
                      >
                        <span
                          style={{
                            overflow: "hidden",
                            textOverflow: "ellipsis",
                            whiteSpace: "nowrap",
                            maxWidth: "160px",
                          }}
                          title={ep.taskTitle}
                        >
                          {ep.taskTitle}
                        </span>
                        <div style={{ display: "flex", gap: "6px", flexShrink: 0 }}>
                          {ep.fileAccuracy != null && (
                            <span
                              style={{
                                color: ep.fileAccuracy >= 0.8 ? "#34d399" : ep.fileAccuracy >= 0.5 ? "#fbbf24" : "#f87171",
                              }}
                            >
                              {(ep.fileAccuracy * 100).toFixed(0)}%
                            </span>
                          )}
                          {ep.insightsCount > 0 && (
                            <span style={{ color: "#a5b4fc" }}>{ep.insightsCount}교훈</span>
                          )}
                        </div>
                      </div>
                    ))}
                  </div>
                </div>
                {/* Phase 16: 경험 건강 점수 */}
                {experienceStats.healthScore !== undefined && (
                  <article
                    style={{
                      borderRadius: "10px",
                      background: "#0f172a",
                      padding: "10px 12px",
                      display: "flex",
                      alignItems: "center",
                      justifyContent: "space-between",
                      gap: "12px",
                    }}
                  >
                    <div>
                      <div style={{ fontSize: "11px", color: "#94a3b8" }}>경험 건강 점수</div>
                      <div style={{ fontSize: "10px", color: "#64748b", marginTop: "2px" }}>
                        성공률·정확도·연속실패·에피소드수 종합
                      </div>
                    </div>
                    <div style={{ display: "flex", alignItems: "baseline", gap: "4px", flexShrink: 0 }}>
                      <span
                        style={{
                          fontSize: "28px",
                          fontWeight: 800,
                          color:
                            experienceStats.healthScore >= 70
                              ? "#34d399"
                              : experienceStats.healthScore >= 40
                              ? "#fbbf24"
                              : "#f87171",
                          letterSpacing: "-1px",
                        }}
                      >
                        {experienceStats.healthScore}
                      </span>
                      <span style={{ fontSize: "14px", color: "#64748b" }}>/100</span>
                    </div>
                    <div
                      style={{
                        width: "80px",
                        height: "8px",
                        borderRadius: "4px",
                        background: "#1e293b",
                        overflow: "hidden",
                        flexShrink: 0,
                      }}
                    >
                      <div
                        style={{
                          width: `${experienceStats.healthScore}%`,
                          height: "100%",
                          borderRadius: "4px",
                          background:
                            experienceStats.healthScore >= 70
                              ? "#34d399"
                              : experienceStats.healthScore >= 40
                              ? "#fbbf24"
                              : "#f87171",
                          transition: "width 0.4s ease",
                        }}
                      />
                    </div>
                  </article>
                )}

                {experienceStats.topAgents && experienceStats.topAgents.length > 0 && (
                  <div
                    style={{
                      borderRadius: "10px",
                      border: "1px solid rgba(148, 163, 184, 0.18)",
                      background: "rgba(15, 23, 42, 0.5)",
                      padding: "8px 10px",
                    }}
                  >
                    <div style={{ fontSize: "11px", color: "#94a3b8", marginBottom: "6px" }}>
                      에이전트 경험 랭킹
                    </div>
                    <div style={{ display: "grid", gap: "4px" }}>
                      {experienceStats.topAgents.map((agent: AgentExperienceSummary) => (
                        <div
                          key={agent.agentId}
                          style={{
                            display: "flex",
                            justifyContent: "space-between",
                            alignItems: "center",
                            fontSize: "11px",
                            color: "#cbd5e1",
                          }}
                        >
                          <span
                            style={{
                              overflow: "hidden",
                              textOverflow: "ellipsis",
                              whiteSpace: "nowrap",
                              maxWidth: "120px",
                            }}
                            title={agent.agentId}
                          >
                            {agent.agentId}
                          </span>
                          <div style={{ display: "flex", gap: "8px", flexShrink: 0, fontSize: "10px" }}>
                            <span
                              style={{
                                color: agent.successRate >= 0.8 ? "#34d399" : agent.successRate >= 0.5 ? "#fbbf24" : "#f87171",
                              }}
                              title="성공률"
                            >
                              {(agent.successRate * 100).toFixed(0)}%성공
                            </span>
                            <span style={{ color: "#a5b4fc" }} title="경험 점수">
                              {agent.experienceScore > 0 ? "+" : ""}{agent.experienceScore}pt
                            </span>
                            <span style={{ color: "#64748b" }} title="에피소드 수">
                              {agent.episodeCount}건
                            </span>
                          </div>
                        </div>
                      ))}
                    </div>
                  </div>
                )}
              </div>
            )}
          </div>

          {/* Phase 33: Agent Heatmap — 에이전트 × 단계별 성공률 */}
          {agentHeatmap && agentHeatmap.rows.length > 0 && (
            <div
              style={{
                borderRadius: "10px",
                border: "1px solid rgba(148, 163, 184, 0.18)",
                background: "rgba(15, 23, 42, 0.5)",
                padding: "8px 10px",
                marginTop: "8px",
              }}
            >
              <div style={{ fontSize: "11px", color: "#94a3b8", marginBottom: "8px" }}>
                에이전트 × 단계 성공률 히트맵
              </div>
              {/* 헤더 */}
              <div style={{ display: "grid", gridTemplateColumns: `140px repeat(${agentHeatmap.stages.length}, 1fr)`, gap: "3px", marginBottom: "4px" }}>
                <div style={{ fontSize: "10px", color: "#64748b" }}>에이전트</div>
                {agentHeatmap.stages.map((stage) => (
                  <div key={stage} style={{ fontSize: "10px", color: "#64748b", textAlign: "center" }}>{stage}</div>
                ))}
              </div>
              {/* 행 */}
              {agentHeatmap.rows.map((row) => (
                <div
                  key={row.agentId}
                  style={{ display: "grid", gridTemplateColumns: `140px repeat(${agentHeatmap.stages.length}, 1fr)`, gap: "3px", marginBottom: "3px" }}
                >
                  <div
                    style={{ fontSize: "10px", color: "#cbd5e1", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}
                    title={row.agentId}
                  >
                    {row.agentId}
                  </div>
                  {agentHeatmap.stages.map((stage) => {
                    const rate = row.stageSuccessRates[stage];
                    const total = row.stageTotalCounts[stage] ?? 0;
                    const bg =
                      rate === undefined
                        ? "rgba(30,41,59,0.4)"
                        : rate >= 0.8
                        ? "rgba(52,211,153,0.25)"
                        : rate >= 0.5
                        ? "rgba(251,191,36,0.25)"
                        : "rgba(248,113,113,0.25)";
                    const textColor =
                      rate === undefined ? "#475569" : rate >= 0.8 ? "#34d399" : rate >= 0.5 ? "#fbbf24" : "#f87171";
                    return (
                      <div
                        key={stage}
                        title={rate !== undefined ? `${stage}: ${(rate * 100).toFixed(0)}% (${total}건)` : `${stage}: 데이터 없음`}
                        style={{ textAlign: "center", fontSize: "10px", background: bg, borderRadius: "4px", padding: "2px 0", color: textColor }}
                      >
                        {rate !== undefined ? `${(rate * 100).toFixed(0)}%` : "—"}
                      </div>
                    );
                  })}
                </div>
              ))}
            </div>
          )}

          {/* Phase 42: 사이클 완료율 위젯 */}
          {cycleCompletion && (
            <div style={{ background: "#1a1a2e", border: "1px solid #333", borderRadius: 8, padding: 16, marginBottom: 16, marginTop: 8 }}>
              <div style={{ fontWeight: 700, color: "#e0e0e0", marginBottom: 8, fontSize: 12 }}>
                사이클 완료율
              </div>
              <div style={{ display: "flex", gap: 16, alignItems: "center" }}>
                <div style={{ textAlign: "center" }}>
                  <div style={{ fontSize: 28, fontWeight: 700, color: cycleCompletion.successRate >= 0.7 ? "#4ade80" : cycleCompletion.successRate >= 0.4 ? "#facc15" : "#f87171" }}>
                    {Math.round(cycleCompletion.successRate * 100)}%
                  </div>
                  <div style={{ fontSize: 11, color: "#888" }}>성공률</div>
                </div>
                <div style={{ flex: 1, display: "grid", gridTemplateColumns: "1fr 1fr 1fr", gap: 8 }}>
                  <div style={{ textAlign: "center", background: "#0f0f1a", borderRadius: 6, padding: "8px 4px" }}>
                    <div style={{ fontSize: 18, fontWeight: 700, color: "#e0e0e0" }}>{cycleCompletion.totalCycles}</div>
                    <div style={{ fontSize: 10, color: "#666" }}>전체</div>
                  </div>
                  <div style={{ textAlign: "center", background: "#0f0f1a", borderRadius: 6, padding: "8px 4px" }}>
                    <div style={{ fontSize: 18, fontWeight: 700, color: "#4ade80" }}>{cycleCompletion.successCount}</div>
                    <div style={{ fontSize: 10, color: "#666" }}>성공</div>
                  </div>
                  <div style={{ textAlign: "center", background: "#0f0f1a", borderRadius: 6, padding: "8px 4px" }}>
                    <div style={{ fontSize: 18, fontWeight: 700, color: "#f87171" }}>{cycleCompletion.failureCount}</div>
                    <div style={{ fontSize: 10, color: "#666" }}>실패</div>
                  </div>
                </div>
              </div>
            </div>
          )}

          {/* Phase 49: CEO 지시 이력 위젯 */}
          {directiveHistory && directiveHistory.items.length > 0 && (
            <div style={{ background: "#1a1a2e", border: "1px solid #333", borderRadius: 8, padding: 16, marginBottom: 16, marginTop: 8 }}>
              <div style={{ fontWeight: 700, color: "#e0e0e0", marginBottom: 8, fontSize: 12 }}>
                CEO 지시 이력
              </div>
              <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
                {directiveHistory.items.slice(0, 5).map((item) => {
                  const successRate = item.episodeCount > 0 ? item.successCount / item.episodeCount : null;
                  const dotColor = successRate === null ? "#888" : successRate >= 0.7 ? "#4ade80" : successRate >= 0.4 ? "#facc15" : "#f87171";
                  return (
                    <div key={item.directiveId} style={{ display: "flex", alignItems: "center", gap: 8, background: "#0f0f1a", borderRadius: 6, padding: "6px 10px" }}>
                      <div style={{ width: 8, height: 8, borderRadius: "50%", background: dotColor, flexShrink: 0 }} />
                      <div style={{ flex: 1, fontSize: 11, color: "#ccc", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                        {item.instructionPreview}
                      </div>
                      <div style={{ fontSize: 10, color: "#888", flexShrink: 0 }}>ep:{item.episodeCount}</div>
                    </div>
                  );
                })}
              </div>
            </div>
          )}

          {/* Phase 24: Episode Timeline — 30일 날짜별 성공/실패 bar */}
          {experienceTimeline && experienceTimeline.items.length > 0 && (
            <div
              style={{
                borderRadius: "10px",
                border: "1px solid rgba(148, 163, 184, 0.18)",
                background: "rgba(15, 23, 42, 0.5)",
                padding: "8px 10px",
                marginTop: "8px",
              }}
            >
              <div
                style={{
                  fontSize: "11px",
                  color: "#94a3b8",
                  marginBottom: "6px",
                }}
              >
                최근 {experienceTimeline.days}일 활동
              </div>
              <div
                style={{
                  display: "flex",
                  alignItems: "flex-end",
                  gap: "2px",
                  height: "32px",
                }}
              >
                {experienceTimeline.items.map((item: EpisodeDayItem) => {
                  const maxTotal = Math.max(
                    1,
                    ...experienceTimeline.items.map(
                      (i: EpisodeDayItem) => i.totalCount,
                    ),
                  );
                  const barH = Math.max(
                    2,
                    Math.round((item.totalCount / maxTotal) * 28),
                  );
                  const hasFailure = item.failureCount > 0;
                  const allFailed =
                    item.failureCount > 0 && item.successCount === 0;
                  return (
                    <div
                      key={item.date}
                      title={`${item.date}: 성공${item.successCount} 실패${item.failureCount}`}
                      style={{
                        flex: 1,
                        height: `${barH}px`,
                        borderRadius: "2px",
                        background:
                          item.totalCount === 0
                            ? "rgba(100,116,139,0.15)"
                            : allFailed
                              ? "#f87171"
                              : hasFailure
                                ? "#fbbf24"
                                : "#34d399",
                        cursor: "default",
                        alignSelf: "flex-end",
                        minHeight: "2px",
                      }}
                    />
                  );
                })}
              </div>
              <div
                style={{
                  display: "flex",
                  justifyContent: "space-between",
                  fontSize: "9px",
                  color: "#475569",
                  marginTop: "2px",
                }}
              >
                <span>
                  {experienceTimeline.items[0]?.date.slice(5) ?? ""}
                </span>
                <span>
                  {experienceTimeline.items[
                    experienceTimeline.items.length - 1
                  ]?.date.slice(5) ?? ""}
                </span>
              </div>
            </div>
          )}
        </section>

        {/* ── 3. 사이클 단계 ── */}
        <div className="ceo-cycle-bar">
          {EXECUTION_STAGES.map((stage, index) => {
            const progress = runtimeStageContext.stageProgress[stage];
            return (
              <div key={stage} className="ceo-cycle-step-wrapper">
                <button
                  type="button"
                  className={`ceo-cycle-step ceo-cycle-${progress}`}
                  onClick={() => setFocusedStage(stage)}
                  title={STAGE_GUIDES[stage].ceoAction}
                >
                  <span className="ceo-cycle-dot">
                    {progress === "done" ? "✓" : progress === "current" ? "●" : String(index + 1)}
                  </span>
                  <span className="ceo-cycle-label">{STAGE_GUIDES[stage].label}</span>
                </button>
                {index < EXECUTION_STAGES.length - 1 && (
                  <span className={`ceo-cycle-connector${progress === "done" ? " ceo-cycle-connector-done" : ""}`} />
                )}
              </div>
            );
          })}
        </div>
        {runtimeStageContext.stageSummary && (
          <p className="ceo-stage-summary-text">
            {truncateMessage(runtimeStageContext.stageSummary, 100)}
          </p>
        )}

        {/* ── 4. COMPOUND 후속 제안 ── */}
        <div className="ceo-compound-suggest">
          <p className="ceo-compound-suggest-text">{compoundFollowUpStatusText}</p>
          <div className="ceo-compound-suggest-actions">
            <button
              type="button"
              className="ceo-compound-suggest-btn"
              disabled={!canApplyFollowUpDraft}
              onClick={() => {
                if (!compoundFollowUpSuggestion?.directiveDraft) {
                  setDirectiveMessage("반영할 후속 directive 초안이 아직 없습니다.");
                  return;
                }
                setDirectiveInstruction(compoundFollowUpSuggestion.directiveDraft);
                setDirectiveMessage("COMPOUND 후속 제안을 지시 입력창에 반영했습니다.");
              }}
            >
              ↑ 지시로 반영
            </button>
            <button
              type="button"
              className={`ceo-compound-suggest-btn${autoFollowUpEnabled ? " ceo-compound-suggest-btn-active" : ""}`}
              disabled={!autoFollowUpEnabled && !canEnableAutoFollowUp}
              aria-pressed={autoFollowUpEnabled}
              onClick={() => {
                if (autoFollowUpEnabled) {
                  if (submitDirectiveMutation.isPending || autoFollowUpSubmittingRef.current) {
                    autoFollowUpStopAfterCurrentRef.current = true;
                    setDirectiveMessage("현재 진행 중인 후속 실행이 끝나면 자동 연쇄 실행을 중지합니다.");
                    return;
                  }
                  autoFollowUpStopAfterCurrentRef.current = false;
                  autoFollowUpRetryAfterMsRef.current = 0;
                  setAutoFollowUpEnabledForCurrentWorkdir(false);
                  setDirectiveMessage("후속 자동 연쇄 실행을 중지했습니다.");
                  return;
                }
                if (!hasChiefTarget) {
                  setDirectiveMessage("자동 후속 실행 전 orchestrator 에이전트를 최소 1명 생성해 주세요.");
                  return;
                }
                autoFollowUpSubmittedKeysRef.current.clear();
                autoFollowUpStopAfterCurrentRef.current = false;
                autoFollowUpRetryAfterMsRef.current = 0;
                setAutoFollowUpEnabledForCurrentWorkdir(true);
                setDirectiveMessage("자동 연쇄 실행을 ON으로 전환했습니다. 후속 제안이 나오면 계속 자동 실행합니다.");
              }}
            >
              {autoFollowUpEnabled
                ? autoFollowUpStopAfterCurrentRef.current
                  ? "↻ 자동 연쇄 실행 ON (중지 예약)"
                  : "↻ 자동 연쇄 실행 ON"
                : "↻ 자동 연쇄 실행 OFF"}
            </button>
          </div>
        </div>
        {autoFollowUpEnabled && (
          <p className="ceo-feedback-meta">
            {autoFollowUpStopAfterCurrentRef.current
              ? "자동 연쇄 실행 OFF 예약: 현재 실행 중인 1건 완료 후 중지합니다."
              : "자동 연쇄 실행 ON: 중간에 OFF로 바꾸기 전까지, 후속 제안이 감지되면 자동으로 실행합니다."}
          </p>
        )}

        {/* ── 5. 승인 필요 ── */}
        {runtimeStageContext.inbox.length > 0 && (
          <section className="ceo-inbox-section">
            <header className="ceo-section-header">
              <span>🔔 승인 필요</span>
              <span className="ceo-badge ceo-badge-orange">{runtimeStageContext.inbox.length}</span>
            </header>
            <div className="ceo-approval-list">
              {runtimeStageContext.inbox.map((item) => {
                const transition = resolveInboxTransition(item);
                const canApprove = !!transition;
                const isUserApprovalNeeded = item.requiresUserApproval;
                const templateStage = item.stage === "BLOCKED" ? "REVIEW" : item.stage;
                const blockedGuide = item.stage === "BLOCKED" ? buildBlockedGuide(item) : null;

                return (
                  <article key={item.id} className={`ceo-approval-item ceo-approval-level-${item.level}`}>
                    <div className="ceo-approval-meta">
                      <span className={`ceo-stage-tag ceo-stage-tag-${item.level}`}>
                        {item.stage === "BLOCKED"
                          ? item.fromStage && item.toStage
                            ? `${item.fromStage} → ${item.toStage}`
                            : "승인 대기"
                          : item.stage}
                      </span>
                      <span className="ceo-approval-time">{formatRelativeTime(item.updatedAt, activityNowMs)}</span>
                    </div>
                    <p className="ceo-approval-title">{truncateMessage(item.title, 60)}</p>
                    {isUserApprovalNeeded && (
                      <p className="ceo-approval-user-badge">CEO 최종 승인 필요</p>
                    )}
                    {blockedGuide && (
                      <section className="ceo-blocked-guide" aria-label={`${item.workId} 차단 가이드`}>
                        <p className="ceo-blocked-guide-title">{blockedGuide.headline}</p>
                        <p className="ceo-blocked-reason">
                          유형: <span>{blockedGuide.typeLabel}</span>
                        </p>
                        <p className="ceo-blocked-cause">{blockedGuide.businessCause}</p>
                        <p className="ceo-blocked-reason">
                          원인 로그: <span>{truncateMessage(blockedGuide.reasonSummary, 160)}</span>
                        </p>
                        <p className="ceo-blocked-guide-subtitle">해결 순서</p>
                        <ol className="ceo-blocked-steps">
                          {blockedGuide.actions.map((action, index) => (
                            <li key={`${item.id}-blocked-step-${index}`}>{action}</li>
                          ))}
                        </ol>
                        <p className="ceo-blocked-guide-subtitle">지시 템플릿</p>
                        <pre className="ceo-blocked-template">{blockedGuide.directiveTemplate}</pre>
                      </section>
                    )}
                    <div className="ceo-approval-actions">
                      <button
                        type="button"
                        className="ceo-btn-ghost"
                        onClick={() => {
                          const templateText = blockedGuide
                            ? blockedGuide.directiveTemplate
                            : buildStageDirectiveTemplate(templateStage, {
                                workId: item.workId,
                                title: item.title,
                                status: runtimeStageContext.activeStatus,
                              });
                          setDirectiveInstruction(
                            templateText,
                          );
                          setDirectiveMessage(`${item.workId} 대응 지시 템플릿을 입력했습니다.`);
                        }}
                      >
                        지시 작성
                      </button>
                      <button
                        type="button"
                        className="ceo-btn-approve"
                        onClick={() => createApprovalEventMutation.mutate(item)}
                        disabled={!canApprove || createApprovalEventMutation.isPending}
                      >
                        {createApprovalEventMutation.isPending && activeApprovalItemId === item.id
                          ? "처리 중..."
                          : "승인 →"}
                      </button>
                    </div>
                  </article>
                );
              })}
            </div>
          </section>
        )}

        {/* ── 6. 업무 현황 ── */}
        <section className="ceo-tasks-section">
          <header className="ceo-section-header">
            <span>📋 업무 현황</span>
            {workTasks.length > 0 && (
              <span className="ceo-badge">{workTasks.length}</span>
            )}
          </header>
          {workTasks.length === 0 ? (
            <div className="ceo-empty-state">
              <span>🏢</span>
              <p>진행 중인 업무가 없습니다</p>
            </div>
          ) : (
            <div className="ceo-task-list">
              {visibleWorkTasks.map((task) => {
                const isPaused = task.status === "paused";
                const isDone = isCompletedTaskStatus(task.status);
                const normalizedTaskStatus = task.status.trim().toLowerCase();
                const isBlocked = normalizedTaskStatus === "blocked";
                const isInProgress = [
                  "working", "work", "in-progress", "reviewing", "review", "compounding", "solo_executing",
                ].includes(normalizedTaskStatus);

                const statusMeta = isDone
                  ? { label: "완료", color: "#4ade80", icon: "✓" }
                  : isPaused
                    ? { label: "정지됨", color: "#94a3b8", icon: "⏸" }
                    : isBlocked
                      ? { label: "차단됨", color: "#f87171", icon: "⛔" }
                    : normalizedTaskStatus === "plan" || normalizedTaskStatus === "planning"
                      ? { label: "기획 중", color: "#60a5fa", icon: "🗺" }
                      : normalizedTaskStatus === "work" || normalizedTaskStatus === "working"
                        ? { label: "실행 중", color: "#34d399", icon: "⚡" }
                        : normalizedTaskStatus === "review" || normalizedTaskStatus === "reviewing"
                          ? { label: "검토 중", color: "#f59e0b", icon: "🔍" }
                          : normalizedTaskStatus === "compound" || normalizedTaskStatus === "compounding"
                            ? { label: "통합 중", color: "#a78bfa", icon: "🔗" }
                            : normalizedTaskStatus === "solo_executing"
                              ? { label: "Solo 실행", color: "#22d3ee", icon: "⚡" }
                              : { label: task.status.toUpperCase(), color: "#94a3b8", icon: "◎" };
                const executionModeMeta = task.executionMode === "solo"
                  ? { label: "Solo", color: "#22d3ee" }
                  : task.executionMode === "standard"
                    ? { label: "Standard", color: "#60a5fa" }
                    : task.executionMode === "full"
                      ? { label: "Full", color: "#a78bfa" }
                      : null;
                const relatedWorkId = extractRelatedWorkId(task);
                const taskTitle = toFriendlyTaskTitle(task);
                const codeChangeDodEvidence = buildCodeChangeDodEvidence(task);
                const codeChangePolicyAssessment = assessCodeChangeOnlyTask({
                  title: task.title,
                  dod: task.dod,
                });
                const showCodeChangePanel =
                  codeChangeDodEvidence !== null ||
                  codeChangePolicyAssessment.policyOnlyRequested ||
                  codeChangePolicyAssessment.hasSourceFileDod;

                return (
                  <article
                    key={task.workId}
                    className={`ceo-task-item${isDone ? " ceo-task-done" : ""}${isPaused ? " ceo-task-paused" : ""}`}
                  >
                    <div className="ceo-task-top">
                      <span
                        className="ceo-task-status-badge"
                        style={{
                          color: statusMeta.color,
                          borderColor: `${statusMeta.color}30`,
                          background: `${statusMeta.color}12`,
                        }}
                      >
                        {statusMeta.icon} {statusMeta.label}
                      </span>
                      {executionModeMeta && (
                        <span
                          className="ceo-task-status-badge"
                          style={{
                            color: executionModeMeta.color,
                            borderColor: `${executionModeMeta.color}30`,
                            background: `${executionModeMeta.color}12`,
                            fontSize: "10px",
                            marginLeft: "4px",
                          }}
                        >
                          {executionModeMeta.label}
                        </span>
                      )}
                    </div>
                    <p className="ceo-task-title">{taskTitle}</p>
                    <p className="ceo-task-work-id" title={task.workId}>
                      workId: {task.workId}
                    </p>
                    {/* Phase 60: WORK 진행률 바 */}
                    {!isDone && agentProgressMap[task.workId] !== undefined && (
                      <div style={{ marginTop: "6px" }}>
                        <div
                          style={{
                            height: "4px",
                            borderRadius: "2px",
                            background: "#1e293b",
                            overflow: "hidden",
                          }}
                        >
                          <div
                            style={{
                              height: "100%",
                              width: `${agentProgressMap[task.workId]}%`,
                              background: "#38bdf8",
                              transition: "width 0.3s ease",
                            }}
                          />
                        </div>
                        <span style={{ fontSize: "11px", color: "#94a3b8" }}>
                          WORK {agentProgressMap[task.workId]}%
                        </span>
                      </div>
                    )}
                    {relatedWorkId && (
                      <p className="ceo-task-related" title={relatedWorkId}>
                        related: {relatedWorkId}
                      </p>
                    )}
                    {showCodeChangePanel && (
                      <section
                        style={{
                          marginTop: "8px",
                          padding: "8px",
                          borderRadius: "8px",
                          border: "1px solid rgba(148, 163, 184, 0.24)",
                          background: "rgba(15, 23, 42, 0.38)",
                        }}
                      >
                        <p
                          style={{
                            margin: 0,
                            fontSize: "11px",
                            color: "#cbd5e1",
                            fontWeight: 600,
                          }}
                        >
                          코드 변경형 DoD 상태
                        </p>
                        <div style={{ display: "flex", flexWrap: "wrap", gap: "6px", marginTop: "6px" }}>
                          {codeChangePolicyAssessment.policyOnlyRequested && (
                            <span
                              style={{
                                fontSize: "10px",
                                fontWeight: 700,
                                padding: "2px 6px",
                                borderRadius: "999px",
                                border: "1px solid rgba(148, 163, 184, 0.35)",
                                background: "rgba(30, 41, 59, 0.45)",
                                color: "#cbd5e1",
                              }}
                            >
                              POLICY · code-change-only
                            </span>
                          )}
                          {codeChangePolicyAssessment.policyOnlyRequested && (
                            <span
                              style={{
                                fontSize: "10px",
                                fontWeight: 700,
                                padding: "2px 6px",
                                borderRadius: "999px",
                                border: `1px solid ${codeChangePolicyAssessment.isCompliant ? "rgba(74, 222, 128, 0.45)" : "rgba(248, 113, 113, 0.5)"}`,
                                background: codeChangePolicyAssessment.isCompliant
                                  ? "rgba(34, 197, 94, 0.15)"
                                  : "rgba(239, 68, 68, 0.15)",
                                color: codeChangePolicyAssessment.isCompliant ? "#86efac" : "#fca5a5",
                              }}
                            >
                              {codeChangePolicyAssessment.isCompliant
                                ? "COMPLIANT"
                                : "범위 보강 필요"}
                            </span>
                          )}
                          {codeChangePolicyAssessment.hasArtifactOnlyRisk && (
                            <span
                              style={{
                                fontSize: "10px",
                                fontWeight: 700,
                                padding: "2px 6px",
                                borderRadius: "999px",
                                border: "1px solid rgba(248, 113, 113, 0.5)",
                                background: "rgba(239, 68, 68, 0.15)",
                                color: "#fca5a5",
                              }}
                            >
                              artifact-only 위험
                            </span>
                          )}
                          {codeChangePolicyAssessment.hasArtifactOnlyGuard && (
                            <span
                              style={{
                                fontSize: "10px",
                                fontWeight: 700,
                                padding: "2px 6px",
                                borderRadius: "999px",
                                border: "1px solid rgba(125, 211, 252, 0.4)",
                                background: "rgba(14, 165, 233, 0.14)",
                                color: "#bae6fd",
                              }}
                            >
                              artifact-only 금지 명시
                            </span>
                          )}
                          {codeChangeDodEvidence?.map((item) => (
                            <span
                              key={`${task.workId}-${item.key}`}
                              style={{
                                fontSize: "10px",
                                fontWeight: 700,
                                padding: "2px 6px",
                                borderRadius: "999px",
                                border: `1px solid ${item.passed ? "rgba(74, 222, 128, 0.45)" : "rgba(148, 163, 184, 0.35)"}`,
                                background: item.passed ? "rgba(34, 197, 94, 0.15)" : "rgba(148, 163, 184, 0.12)",
                                color: item.passed ? "#86efac" : "#cbd5e1",
                              }}
                            >
                              {item.passed ? "PASS" : "대기"} · {item.label}
                            </span>
                          ))}
                        </div>
                        {codeChangePolicyAssessment.policyOnlyRequested &&
                          !codeChangePolicyAssessment.isCompliant && (
                            <p
                              style={{
                                margin: "6px 0 0",
                                fontSize: "10px",
                                color: "#fca5a5",
                              }}
                            >
                              코드 변경 범위(파일/모듈/테스트) 또는 프로젝트 소스 파일 변경 DoD가 필요합니다.
                            </p>
                          )}
                      </section>
                    )}
                    {!isDone && (
                      <div className="ceo-task-actions">
                        {isBlocked ? (
                          <button
                            type="button"
                            className="ceo-btn-primary"
                            disabled={retryTaskMutation.isPending}
                            onClick={() => retryTaskMutation.mutate(task.workId)}
                          >
                            ↻ 재시도
                          </button>
                        ) : !isPaused ? (
                          <button
                            type="button"
                            className="ceo-btn-ghost"
                            disabled={pauseTaskMutation.isPending}
                            onClick={() => pauseTaskMutation.mutate(task.workId)}
                          >
                            ⏸ 일시정지
                          </button>
                        ) : (
                          <button
                            type="button"
                            className="ceo-btn-ghost"
                            disabled={resumeTaskMutation.isPending}
                            onClick={() => resumeTaskMutation.mutate(task.workId)}
                          >
                            ▶ 재개
                          </button>
                        )}
                        <button
                          type="button"
                          className="ceo-btn-danger"
                          disabled={deleteTaskMutation.isPending || isInProgress}
                          title={isInProgress ? "실행 중 업무는 먼저 일시정지하세요" : undefined}
                          onClick={() => {
                            if (!confirm(`정말 삭제하시겠습니까?\n\n${task.workId}`)) return;
                            deleteTaskMutation.mutate(task.workId);
                          }}
                        >
                          삭제
                        </button>
                      </div>
                    )}
                  </article>
                );
              })}
              {hasMoreWorkTasks && (
                <button
                  type="button"
                  className="ceo-btn-ghost"
                  onClick={() => setIsTaskListExpanded((previous) => !previous)}
                >
                  {isTaskListExpanded
                    ? "접기"
                    : `더보기 (${hiddenWorkTaskCount}개)`}
                </button>
              )}
            </div>
          )}
        </section>

        {/* ── 7. 하단 버튼 + 고급 설정 ── */}
        <div className="ceo-bottom-row">
          {normalizedWorkdir && (
            <button
              type="button"
              className="ceo-terminal-btn"
              onClick={() => setIsLogTerminalOpen(true)}
            >
              ❯_ 터미널
            </button>
          )}
          <details className="ceo-advanced-details">
            <summary className="ceo-advanced-summary">⚙ 고급 옵션 (숙련자 전용)</summary>
            <div className="ceo-advanced-body">
              <p className="ceo-adv-hint">
                자동 실행으로 해결되지 않을 때만 설정을 변경하세요.
              </p>
              {shouldShowAdvancedRecoveryWarning && (
                <p className="ceo-adv-hint">
                  현재 작업은 자동 복구 중입니다. 즉시 변경보다 원인 확인을 먼저 권장합니다.
                </p>
              )}
              {isAdvancedOptionLocked && (
                <>
                  <p className="ceo-adv-hint">
                    승인 전결 조건이 충족되지 않아 고급 옵션 변경이 잠겨 있습니다.
                  </p>
                  <div className="ceo-adv-actions">
                    <button
                      type="button"
                      className="ceo-btn-ghost"
                      onClick={() => {
                        document
                          .querySelector(".ceo-inbox-section")
                          ?.scrollIntoView({ behavior: "smooth", block: "start" });
                      }}
                    >
                      승인 요청으로 이동
                    </button>
                  </div>
                </>
              )}

              <fieldset className="ceo-adv-gated-area" disabled={isAdvancedOptionLocked}>
                {/* 실행 설정 */}
                <div className="ceo-adv-section">
                  <p className="ceo-adv-title">실행 설정</p>
                  <label className="ceo-adv-label">
                    CLI 타임아웃 (ms)
                    <input
                      type="number"
                      min={1000}
                      step={1000}
                      value={executionSettingsDraft.cliTimeoutMs}
                      onChange={(event) =>
                        setExecutionSettingsDraft((previous) => ({
                          ...previous,
                          cliTimeoutMs: Math.max(1000, Number(event.target.value) || 1000),
                        }))
                      }
                    />
                  </label>
                  <label className="ceo-adv-label">
                    기준 브랜치
                    <input
                      type="text"
                      value={executionSettingsDraft.baseBranch}
                      onChange={(event) =>
                        setExecutionSettingsDraft((previous) => ({
                          ...previous,
                          baseBranch: event.target.value,
                        }))
                      }
                      placeholder="main 또는 develop"
                    />
                  </label>
                  <label className="ceo-adv-label ceo-adv-toggle">
                    <input
                      type="checkbox"
                      checked={executionSettingsDraft.directiveAutoApprove}
                      onChange={(event) =>
                        setExecutionSettingsDraft((previous) => ({
                          ...previous,
                          directiveAutoApprove: event.target.checked,
                        }))
                      }
                    />
                    <span>Directive 자동 승인 ({executionSettingsDraft.directiveAutoApprove ? "켜짐" : "꺼짐"})</span>
                  </label>
                  <label className="ceo-adv-label">
                    Codex 옵션
                    <input
                      type="text"
                      value={executionSettingsDraft.codexExtraArgs}
                      onChange={(event) =>
                        setExecutionSettingsDraft((previous) => ({
                          ...previous,
                          codexExtraArgs: event.target.value,
                        }))
                      }
                      placeholder="-s danger-full-access"
                    />
                  </label>
                  <label className="ceo-adv-label">
                    Claude 옵션
                    <input
                      type="text"
                      value={executionSettingsDraft.claudeExtraArgs}
                      onChange={(event) =>
                        setExecutionSettingsDraft((previous) => ({
                          ...previous,
                          claudeExtraArgs: event.target.value,
                        }))
                      }
                      placeholder="-p --dangerously-skip-permissions"
                    />
                  </label>
                  <label className="ceo-adv-label">
                    Gemini 옵션
                    <input
                      type="text"
                      value={executionSettingsDraft.geminiExtraArgs}
                      onChange={(event) =>
                        setExecutionSettingsDraft((previous) => ({
                          ...previous,
                          geminiExtraArgs: event.target.value,
                        }))
                      }
                      placeholder="-y -p"
                    />
                  </label>
                  <p className="ceo-adv-title" style={{ marginTop: "12px" }}>추론 엔진 (Phase R1-R3)</p>
                  <label className="ceo-adv-label">
                    추론 프로바이더
                    <select
                      value={executionSettingsDraft.reasoningProvider ?? ""}
                      onChange={(event) =>
                        setExecutionSettingsDraft((previous) => ({
                          ...previous,
                          reasoningProvider: event.target.value || undefined,
                        }))
                      }
                    >
                      <option value="">자동 (claude)</option>
                      <option value="claude">Claude</option>
                      <option value="gemini">Gemini</option>
                      <option value="codex">Codex</option>
                    </select>
                  </label>
                  <label className="ceo-adv-label">
                    추론 모델 (API 전용)
                    <input
                      type="text"
                      value={executionSettingsDraft.reasoningModel ?? ""}
                      onChange={(event) =>
                        setExecutionSettingsDraft((previous) => ({
                          ...previous,
                          reasoningModel: event.target.value || undefined,
                        }))
                      }
                      placeholder="claude-sonnet-4-6"
                    />
                  </label>
                  <label className="ceo-adv-label">
                    Thinking Budget (API 전용)
                    <input
                      type="number"
                      min={1000}
                      step={1000}
                      value={executionSettingsDraft.reasoningThinkingBudget ?? 8000}
                      onChange={(event) =>
                        setExecutionSettingsDraft((previous) => ({
                          ...previous,
                          reasoningThinkingBudget: Math.max(1000, Number(event.target.value) || 8000),
                        }))
                      }
                    />
                  </label>
                  <div className="ceo-adv-actions">
                    <button
                      type="button"
                      className="ceo-btn-ghost"
                      onClick={() => {
                        if (!runtimeSettingsQuery.data?.execution) {
                          setExecutionSettingsDraft(DEFAULT_EXECUTION_SETTINGS);
                          return;
                        }
                        setExecutionSettingsDraft(runtimeSettingsQuery.data.execution);
                      }}
                      disabled={saveExecutionSettingsMutation.isPending}
                    >
                      되돌리기
                    </button>
                    <button
                      type="button"
                      className="ceo-btn-primary"
                      onClick={() => saveExecutionSettingsMutation.mutate(executionSettingsDraft)}
                      disabled={saveExecutionSettingsMutation.isPending}
                    >
                      {saveExecutionSettingsMutation.isPending ? "저장 중..." : "저장"}
                    </button>
                  </div>
                </div>

                {/* 작업 워크트리 */}
                <div className="ceo-adv-section">
                  <p className="ceo-adv-title">작업 워크트리</p>
                  <p className="ceo-adv-hint">
                    생성 위치: {runtimeWorktreesQuery.data?.root || `${normalizedWorkdir}/.agentCompany/worktrees`}
                  </p>
                  <div className="ceo-adv-actions">
                    <button
                      type="button"
                      className="ceo-btn-ghost"
                      onClick={() => void runtimeWorktreesQuery.refetch()}
                      disabled={runtimeWorktreesQuery.isFetching}
                    >
                      {runtimeWorktreesQuery.isFetching ? "조회 중..." : "목록 새로고침"}
                    </button>
                    <button
                      type="button"
                      className="ceo-btn-danger"
                      onClick={() => deleteAllRuntimeWorktreesMutation.mutate()}
                      disabled={
                        deleteAllRuntimeWorktreesMutation.isPending ||
                        runtimeWorktreeItems.length === 0
                      }
                    >
                      {deleteAllRuntimeWorktreesMutation.isPending
                        ? "정리 중..."
                        : "전체 삭제"}
                    </button>
                  </div>

                  {runtimeWorktreeItems.length === 0 ? (
                    <p className="ceo-adv-hint">현재 남아있는 작업 워크트리가 없습니다.</p>
                  ) : (
                    <div className="ceo-worktree-list">
                      {runtimeWorktreeItems.map((item) => (
                        <div key={item.key} className="ceo-worktree-item">
                          <div className="ceo-worktree-meta">
                            <code>{item.key}</code>
                            <span>{item.branch || "-"}</span>
                            <span>{item.head || "-"}</span>
                          </div>
                          <button
                            type="button"
                            className="ceo-btn-danger"
                            onClick={() => deleteRuntimeWorktreeMutation.mutate(item.key)}
                            disabled={deleteRuntimeWorktreeMutation.isPending}
                          >
                            삭제
                          </button>
                        </div>
                      ))}
                    </div>
                  )}
                </div>

                {/* 스케일링 정책 */}
                <div className="ceo-adv-section">
                  <p className="ceo-adv-title">스케일링 정책</p>
                  <div className="ceo-adv-grid">
                    <label className="ceo-adv-label">
                      최소 인원
                      <input
                        type="number"
                        min={0}
                        value={scalingPolicyDraft.minMembers}
                        onChange={(event) =>
                          setScalingPolicyDraft((previous) => ({
                            ...previous,
                            minMembers: Math.max(0, Number(event.target.value) || 0),
                          }))
                        }
                      />
                    </label>
                    <label className="ceo-adv-label">
                      최대 인원
                      <input
                        type="number"
                        min={scalingPolicyDraft.minMembers}
                        value={scalingPolicyDraft.maxMembers}
                        onChange={(event) =>
                          setScalingPolicyDraft((previous) => ({
                            ...previous,
                            maxMembers: Math.max(previous.minMembers, Number(event.target.value) || previous.minMembers),
                          }))
                        }
                      />
                    </label>
                    <label className="ceo-adv-label">
                      처리량/인원
                      <input
                        type="number"
                        min={1}
                        value={scalingPolicyDraft.targetThroughputPerMember}
                        onChange={(event) =>
                          setScalingPolicyDraft((previous) => ({
                            ...previous,
                            targetThroughputPerMember: Math.max(1, Number(event.target.value) || 1),
                          }))
                        }
                      />
                    </label>
                    <label className="ceo-adv-label">
                      평가 주기 (초)
                      <input
                        type="number"
                        min={10}
                        value={scalingPolicyDraft.evaluationIntervalSec}
                        onChange={(event) =>
                          setScalingPolicyDraft((previous) => ({
                            ...previous,
                            evaluationIntervalSec: Math.max(10, Number(event.target.value) || 10),
                          }))
                        }
                      />
                    </label>
                    <label className="ceo-adv-label">
                      쿨다운 (초)
                      <input
                        type="number"
                        min={60}
                        value={scalingPolicyDraft.cooldownSec}
                        onChange={(event) =>
                          setScalingPolicyDraft((previous) => ({
                            ...previous,
                            cooldownSec: Math.max(60, Number(event.target.value) || 60),
                          }))
                        }
                      />
                    </label>
                  </div>
                  <div className="ceo-adv-actions">
                    <button
                      type="button"
                      className="ceo-btn-ghost"
                      onClick={() => saveScalingPolicyMutation.mutate(scalingPolicyDraft)}
                      disabled={!normalizedWorkdir || saveScalingPolicyMutation.isPending}
                    >
                      {saveScalingPolicyMutation.isPending ? "저장 중..." : "정책 저장"}
                    </button>
                    <button
                      type="button"
                      className="ceo-btn-primary"
                      onClick={() => reconcileScalingMutation.mutate("dashboard-manual")}
                      disabled={!normalizedWorkdir || !selectedGroupId || reconcileScalingMutation.isPending}
                    >
                      {reconcileScalingMutation.isPending ? "처리 중..." : "Reconcile"}
                    </button>
                  </div>
                </div>

                {/* CEO 승인 계정 */}
                <div className="ceo-adv-section">
                  <p className="ceo-adv-title">CEO 승인 계정</p>
                  <label className="ceo-adv-label">
                    User ID
                    <input
                      type="text"
                      value={approvalActor}
                      onChange={(event) => setApprovalActor(event.target.value)}
                      placeholder="ceo-user"
                    />
                  </label>
                  <label className="ceo-adv-label">
                    Token
                    <input
                      type="password"
                      value={approvalToken}
                      onChange={(event) => setApprovalToken(event.target.value)}
                      placeholder="AGENT_COMPANY_USER_APPROVAL_TOKEN"
                    />
                  </label>
                  <p className="ceo-adv-hint">토큰 미설정 시 User ID만으로 승인이 진행됩니다.</p>
                </div>
              </fieldset>

            </div>
          </details>
        </div>

      </section>

      <div 
        className="canvas-container" 
        ref={(el) => {
          canvasRef.current = el;
          setCanvasDroppableRef(el);
        }}
        onMouseDown={handleMouseDown}
        style={{ width: "100%", height: "100%", position: "absolute", top: 0, left: 0 }}
      >
                        <DndContext 
                          sensors={sensors} 
                          collisionDetection={zoomAwareCollisionDetection}
                          onDragStart={handleDragStart}
                          onDragEnd={handleDragEnd}
                        >
                          <div 
            className="canvas-content"
            style={{ 
              transform: `translate(${pan.x}px, ${pan.y}px) scale(${zoom})`,
            }}
          >
            {/* 에이전트 간 지휘 계통 연결선 */}
            <AgentConnectionMap 
              agents={agentsQuery.data ?? []} 
              positions={agentPositions} 
              sizes={agentSizes} 
              reportingPulses={reportingPulses}
              commandPulses={commandPulses}
            />

            {/* 에이전트 캐릭터 목록 (자유 드래그 가능) */}
            <div style={{ pointerEvents: "auto", position: "relative", padding: "40px" }}>
              {agentsQuery.data?.map((agent) => (
                <AgentCharacterCard
                  key={agent.id}
                  agent={agent}
                  latestEvent={agentEventsMap[agent.id] ?? agentEventsMap[agent.roleName]}
                  activitySummary={agentExecutionSummaryMap[agent.id]}
                  branchColor={branchColorMap[agent.id]}
                  isReceivingReport={receivingState[agent.id]}
                />
              ))}
            </div>

            {/* 열려있는 터미널 윈도우들 */}
            {agentsQuery.data?.map((agent) => (
              <AgentWindow 
                key={`window-${agent.id}`} 
                agent={agent} 
                logs={openWindows[agent.id]?.logs ?? []}
              />
            ))}

          </div>
        </DndContext>

        {/* Action Button Group (우상단 고정) */}
        <div
          style={{
            position: "fixed",
            top: "20px",
            right: "20px",
            zIndex: 360,
            display: "flex",
            gap: "12px",
            alignItems: "flex-start",
            flexWrap: "wrap",
            justifyContent: "flex-end",
          }}
        >
          <button
            type="button"
            className={`button dashboard-report-launcher${hasUnreadReports ? " dashboard-report-launcher-alert" : ""}`}
            style={{ fontWeight: "700", padding: "12px 16px" }}
            onClick={() => {
              const nextWorkdir = normalizedWorkdir || reportWorkdirOptions[0] || "";
              if (!nextWorkdir) {
                setDirectiveMessage("먼저 워킹디렉토리를 선택해 주세요.");
                return;
              }
              markReportWorkIdsAsSeen(
                normalizedWorkdir,
                completedWorkTasks.map((task) => task.workId),
              );
              setReportHubWorkdir(nextWorkdir);
              setIsReportHubOpen(true);
            }}
          >
            <span className="dashboard-report-launcher-icon">📋</span>
            <span className="dashboard-report-launcher-label">보고서</span>
            <span className="dashboard-report-launcher-total">{completedTaskCount}</span>
            {hasUnreadReports && (
              <span className="dashboard-report-launcher-unread">NEW {unreadReportCount}</span>
            )}
          </button>

          <button
            className="button"
            style={{ fontWeight: "700", padding: "12px 20px" }}
            onClick={() => setOrgPanelOpen(!isOrgPanelOpen)}
          >
            📊 조직도
          </button>
          
          <button
            className="button"
            style={{ fontWeight: "700", padding: "12px 20px" }}
            onClick={toggleAddPanel}
          >
            ＋ 추가
          </button>

          {/* 에이전트 추가 팝업 */}
          {isAddPanelOpen && (
            <section 
              className="section-card add-agent-popover" 
              style={{ 
                position: "absolute",
                top: "60px",
                right: "0",
                zIndex: 370,
                width: "400px", 
                maxWidth: "calc(100vw - 48px)",
                animation: "fadeIn 0.2s ease-out"
              }}
            >
              <div className="add-agent-popover-header">
                <h3>새 에이전트 생성</h3>
                <button
                  type="button"
                  className="add-agent-popover-close"
                  onClick={() => setAddPanelOpen(false)}
                >
                  ×
                </button>
              </div>
              <Suspense
                fallback={
                  <p className="ceo-feedback-meta" style={{ margin: "8px 0 0" }}>
                    생성 폼 로딩 중...
                  </p>
                }
              >
                <AgentCreateFormLazy onSuccess={() => setAddPanelOpen(false)} />
              </Suspense>
            </section>
          )}

          {/* 조직도 오버레이 */}
          {isOrgPanelOpen && (
            <section 
              className="section-card" 
              style={{ 
                position: "absolute",
                top: "60px",
                right: "0",
                width: "min(1200px, 95vw)",
                maxHeight: "calc(100vh - 100px)",
                overflowY: "auto",
                overscrollBehavior: "contain", // 스크롤 전파 방지
                zIndex: 380,
                padding: 0,
                animation: "fadeIn 0.2s ease-out",
                boxShadow: "0 20px 60px rgba(0, 0, 0, 0.6)",
                border: "1px solid rgba(255, 255, 255, 0.1)",
              }}
            >
              <div 
                style={{ 
                  position: "sticky", 
                  top: 0, 
                  right: 0, 
                  zIndex: 310, 
                  display: "flex", 
                  justifyContent: "flex-end",
                  padding: "16px 20px 0 0"
                }}
              >
                <button
                  type="button"
                  className="add-agent-popover-close"
                  onClick={() => setOrgPanelOpen(false)}
                >
                  ×
                </button>
              </div>
              <div style={{ marginTop: "-40px" }}>
                <Suspense
                  fallback={
                    <div style={{ padding: "24px", color: "#cbd5f5" }}>
                      조직도를 불러오는 중...
                    </div>
                  }
                >
                  <OrganizationPageLazy />
                </Suspense>
              </div>
            </section>
          )}
        </div>

        {/* 캔버스 컨트롤 UI (화면 고정) */}
        <div className="canvas-controls">
          <div className="zoom-indicator">{Math.round(zoom * 100)}%</div>
          <button className="button secondary" style={{ padding: "4px 8px" }} onClick={() => setZoom(zoom + 0.1)}>+</button>
          <button className="button secondary" style={{ padding: "4px 8px" }} onClick={() => setZoom(zoom - 0.1)}>-</button>
          <button className="button secondary" style={{ padding: "4px 8px" }} onClick={() => { setZoom(1); setPan({ x: 0, y: 0 }); }}>초기화</button>
        </div>

        {/* 최상위 드래그 오버레이 (캔버스 밖) */}
        <DragOverlay zIndex={9999}>
          {activeDragId ? (
            <div style={{ 
              width: "80px", 
              height: "80px", 
              borderRadius: "20px", 
              background: "rgba(129, 140, 248, 0.5)",
              border: "2px solid #818cf8",
              boxShadow: "0 0 40px rgba(129, 140, 248, 0.8)",
              display: "flex", 
              alignItems: "center", 
              justifyContent: "center",
              backdropFilter: "blur(12px)",
              cursor: "grabbing"
            }}>
              <span style={{ fontSize: "40px" }}>👤</span>
            </div>
          ) : null}
        </DragOverlay>
      </div>
    </div>
  );
}
