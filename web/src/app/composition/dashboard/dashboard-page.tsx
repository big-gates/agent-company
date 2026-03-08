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
  DashboardAdvancedControls,
} from "@/app/composition/dashboard/dashboard-advanced-controls";
import {
  DashboardApprovalInbox,
  type DashboardApprovalInboxItem,
} from "@/app/composition/dashboard/dashboard-approval-inbox";
import {
  DashboardCycleOverview,
  type DashboardCycleStageItem,
} from "@/app/composition/dashboard/dashboard-cycle-overview";
import {
  DashboardDirectiveHero,
  EMPTY_SIMPLE_DRAFT_CHECKLIST,
  type DashboardDirectiveInputMode,
  type SimpleDirectiveDraftEditable,
  type SimpleDraftChecklist,
} from "@/app/composition/dashboard/dashboard-directive-hero";
import { DashboardInsightsPanel } from "@/app/composition/dashboard/dashboard-insights-panel";
import {
  STAGE_GUIDES,
  buildBlockedGuide,
  buildStageDirectiveTemplate,
  isApprovalGateBlockedItem,
  resolveBlockedRequiresUserApproval,
  resolveBlockedTransition,
  resolveInboxTransition,
  type StageInboxLevel,
  type StageInboxItem,
} from "@/app/composition/dashboard/dashboard-stage-workflow";
import { DashboardAgentActivityRail } from "@/app/composition/dashboard/dashboard-agent-activity-rail";
import {
  ACTIVITY_HISTORY_LIMIT,
  ACTIVITY_RECENT_MS,
  CENTER_STACK_OFFSET,
  clampZoom,
  DEFAULT_AGENT_SIZE,
  DEFAULT_EXECUTION_SETTINGS,
  DEFAULT_SCALING_POLICY,
  SCALING_FEED_LIMIT,
  TASK_LIST_INITIAL_VISIBLE_COUNT,
} from "@/app/composition/dashboard/dashboard-defaults";
import { DashboardExecutiveSummaryBar } from "@/app/composition/dashboard/dashboard-executive-summary-bar";
import { DashboardFloatingActions } from "@/app/composition/dashboard/dashboard-floating-actions";
import { DashboardTaskSection } from "@/app/composition/dashboard/dashboard-task-section";
import { memberScorePolicyDistance } from "@/app/composition/dashboard/dashboard-member-score";
import {
  APPROVAL_USER_ID_KEY,
  APPROVAL_USER_TOKEN_KEY,
  dedupeNonEmptyStrings,
  joinSimpleDraftItems,
  readAutoFollowUpEnabled,
  readLocalStorageValue,
  readSeenReportWorkIds,
  saveAutoFollowUpEnabled,
  saveLocalStorageValue,
  saveSeenReportWorkIds,
  splitSimpleDraftItems,
} from "@/app/composition/dashboard/dashboard-storage";
import {
  getAgentLayout,
  listAgents,
  saveAgentLayout,
  updateAgent,
} from "@/features/agent-management/api/agents-api";
import { AgentCharacterCard } from "@/features/agent-management/ui/agent-character-card";
import { AgentConnectionMap } from "@/features/agent-management/ui/agent-connection-map";
import { AgentWindow } from "@/features/agent-management/ui/agent-window";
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
  AgentHeatmap,
  CycleCompletion,
  DirectiveHistory,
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
import { queryKeys } from "@/shared/api/query-keys";
import {
  type ElementSize,
  type WindowPosition,
  useTerminalStore,
} from "@/shared/state/runtime-shell-store";
import { useRuntimeControlStore } from "@/shared/state/runtime-workspace-store";
import { usePageTitle } from "@/shared/ui/hooks/use-page-title";

const AgentCreateFormLazy = lazy(async () => {
  const module = await import("@/features/agent-management/ui/agent-create-form");
  return { default: module.AgentCreateForm };
});

const OrganizationPageLazy = lazy(async () => {
  const module = await import("@/features/organization/routes/organization-page");
  return { default: module.OrganizationPage };
});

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
  const [directiveInputMode, setDirectiveInputMode] =
    useState<DashboardDirectiveInputMode>("simple");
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
  const nextDirectiveSuggestionText =
    nextDirectiveSuggestion?.hasSuggestion
      ? nextDirectiveSuggestion.suggestedNextDirective ?? null
      : null;

  const resetSimpleDirectiveDraftState = () => {
    setSimpleDirectiveDraft(null);
    setSimpleDirectiveDraftEdit(null);
    setSimpleDraftChecklist(EMPTY_SIMPLE_DRAFT_CHECKLIST);
  };

  const handleDirectiveHeroSubmit = () => {
    const trimmed = directiveInstructionTrimmed;
    if (!trimmed || !normalizedWorkdir) {
      return;
    }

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
  };

  const handleDirectiveInstructionChange = (nextInstruction: string) => {
    setDirectiveInstruction(nextInstruction);
    if (
      simpleDirectiveDraft &&
      simpleDirectiveDraft.sourceInstruction.trim() !== nextInstruction.trim()
    ) {
      resetSimpleDirectiveDraftState();
    }
  };

  const handleDirectiveModeChange = (mode: DashboardDirectiveInputMode) => {
    setDirectiveInputMode(mode);
    resetSimpleDirectiveDraftState();
  };

  const handleSimpleDraftGoalChange = (value: string) => {
    setSimpleDraftChecklist(EMPTY_SIMPLE_DRAFT_CHECKLIST);
    setSimpleDirectiveDraftEdit((previous) =>
      previous ? { ...previous, goal: value } : previous,
    );
  };

  const handleSimpleDraftTargetFilesChange = (value: string) => {
    setSimpleDraftChecklist(EMPTY_SIMPLE_DRAFT_CHECKLIST);
    setSimpleDirectiveDraftEdit((previous) =>
      previous ? { ...previous, targetFilesText: value } : previous,
    );
  };

  const handleSimpleDraftVerificationCommandsChange = (value: string) => {
    setSimpleDraftChecklist(EMPTY_SIMPLE_DRAFT_CHECKLIST);
    setSimpleDirectiveDraftEdit((previous) =>
      previous ? { ...previous, verificationCommandsText: value } : previous,
    );
  };

  const handleSimpleDraftNonGoalsChange = (value: string) => {
    setSimpleDraftChecklist(EMPTY_SIMPLE_DRAFT_CHECKLIST);
    setSimpleDirectiveDraftEdit((previous) =>
      previous ? { ...previous, nonGoalsText: value } : previous,
    );
  };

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

  const directiveSubmitDisabled =
    submitDirectiveMutation.isPending ||
    draftDirectiveMutation.isPending ||
    !normalizedWorkdir ||
    !hasChiefTarget ||
    (isSimpleDirectiveMode && hasSimpleDraftReady && !canSubmitSimpleDraft);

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
  const cycleStageItems: DashboardCycleStageItem[] = EXECUTION_STAGES.map((stage) => ({
    stage,
    label: STAGE_GUIDES[stage].label,
    progress: runtimeStageContext.stageProgress[stage],
    ceoAction: STAGE_GUIDES[stage].ceoAction,
  }));
  const stageSummaryText = runtimeStageContext.stageSummary
    ? truncateMessage(runtimeStageContext.stageSummary, 100)
    : null;
  const autoFollowUpHintText = autoFollowUpEnabled
    ? autoFollowUpStopAfterCurrentRef.current
      ? "자동 연쇄 실행 OFF 예약: 현재 실행 중인 1건 완료 후 중지합니다."
      : "자동 연쇄 실행 ON: 중간에 OFF로 바꾸기 전까지, 후속 제안이 감지되면 자동으로 실행합니다."
    : null;
  const approvalInboxItems: DashboardApprovalInboxItem[] = runtimeStageContext.inbox.map((item) => {
    const transition = resolveInboxTransition(item);
    const blockedGuide = item.stage === "BLOCKED" ? buildBlockedGuide(item) : null;
    const templateStage = item.stage === "BLOCKED" ? "REVIEW" : item.stage;
    const directiveTemplate = blockedGuide
      ? blockedGuide.directiveTemplate
      : buildStageDirectiveTemplate(templateStage, {
          workId: item.workId,
          title: item.title,
          status: runtimeStageContext.activeStatus,
        });

    return {
      id: item.id,
      level: item.level,
      stageLabel:
        item.stage === "BLOCKED"
          ? item.fromStage && item.toStage
            ? `${item.fromStage} → ${item.toStage}`
            : "승인 대기"
          : item.stage,
      updatedAgo: formatRelativeTime(item.updatedAt, activityNowMs),
      title: truncateMessage(item.title, 60),
      workId: item.workId,
      isUserApprovalNeeded: Boolean(item.requiresUserApproval),
      blockedGuide: blockedGuide
        ? {
            ...blockedGuide,
            reasonSummary: truncateMessage(blockedGuide.reasonSummary, 160),
          }
        : null,
      canApprove: Boolean(transition),
      isApproving:
        createApprovalEventMutation.isPending && activeApprovalItemId === item.id,
      onDraftDirective: () => {
        setDirectiveInstruction(directiveTemplate);
        setDirectiveMessage(`${item.workId} 대응 지시 템플릿을 입력했습니다.`);
      },
      onApprove: () => createApprovalEventMutation.mutate(item),
    };
  });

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
      <DashboardExecutiveSummaryBar
        liveAgentCount={liveAgentCount}
        totalTasks={summary.goalCount}
        issueCount={summary.blockedGoalCount}
      />
      <DashboardAgentActivityRail
        agents={agentsQuery.data ?? []}
        executionStatusCounts={executionStatusCounts}
        snapshots={agentExecutionSnapshots}
        formatOrgLevelLabel={toFriendlyOrgLevelLabel}
        formatHistoryLabel={toFriendlyActivityHistoryLabel}
        formatMemo={toFriendlyActivityMemo}
        truncateMessage={truncateMessage}
      />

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
        <DashboardDirectiveHero
          hasChiefTarget={hasChiefTarget}
          isSimpleDirectiveMode={isSimpleDirectiveMode}
          directiveInstruction={directiveInstruction}
          directivePriority={directivePriority}
          directiveRiskLevel={directiveRiskLevel}
          nextDirectiveSuggestionText={nextDirectiveSuggestionText}
          onApplyNextDirectiveSuggestion={() => {
            setDirectiveInstruction(nextDirectiveSuggestionText ?? "");
          }}
          onSelectSimpleMode={() => handleDirectiveModeChange("simple")}
          onSelectAdvancedMode={() => handleDirectiveModeChange("advanced")}
          onDirectiveInstructionChange={handleDirectiveInstructionChange}
          onDirectivePriorityChange={setDirectivePriority}
          onDirectiveRiskLevelChange={setDirectiveRiskLevel}
          onSubmit={handleDirectiveHeroSubmit}
          simpleDirectiveDraft={simpleDirectiveDraft}
          simpleDirectiveDraftEdit={simpleDirectiveDraftEdit}
          simpleDraftChecklist={simpleDraftChecklist}
          onSimpleDraftGoalChange={handleSimpleDraftGoalChange}
          onSimpleDraftTargetFilesChange={handleSimpleDraftTargetFilesChange}
          onSimpleDraftVerificationCommandsChange={handleSimpleDraftVerificationCommandsChange}
          onSimpleDraftNonGoalsChange={handleSimpleDraftNonGoalsChange}
          onScopeReviewedChange={(checked) =>
            setSimpleDraftChecklist((previous) => ({
              ...previous,
              scopeReviewed: checked,
            }))
          }
          onVerificationReviewedChange={(checked) =>
            setSimpleDraftChecklist((previous) => ({
              ...previous,
              verificationReviewed: checked,
            }))
          }
          onRegenerateSimpleDraft={() => {
            if (!directiveInstructionTrimmed) {
              return;
            }

            setSimpleDraftChecklist(EMPTY_SIMPLE_DRAFT_CHECKLIST);
            draftDirectiveMutation.mutate(directiveInstructionTrimmed);
          }}
          canRegenerateSimpleDraft={
            !draftDirectiveMutation.isPending && Boolean(directiveInstructionTrimmed)
          }
          hasSimpleDraftReady={hasSimpleDraftReady}
          canSubmitSimpleDraft={canSubmitSimpleDraft}
          isSubmitPending={submitDirectiveMutation.isPending}
          isDraftPending={draftDirectiveMutation.isPending}
          submitDisabled={directiveSubmitDisabled}
          directiveMessage={directiveMessage}
          directiveComplexityWarning={directiveComplexityWarning}
          activeExecutionMessage={activeExecutionMessage}
          showRuntimeControls={Boolean(normalizedWorkdir)}
          runtimePaused={runtimePaused}
          isPauseRuntimePending={pauseRuntimeMutation.isPending}
          isResumeRuntimePending={resumeRuntimeMutation.isPending}
          onPauseRuntime={() => pauseRuntimeMutation.mutate()}
          onResumeRuntime={() => resumeRuntimeMutation.mutate()}
        />

        {/* ── 2. 현황 요약 KPI ── */}
        <DashboardInsightsPanel
          inProgressTaskCount={inProgressTaskCount}
          inboxCount={runtimeStageContext.inbox.length}
          completedTaskCount={completedTaskCount}
          stageInputTokenSummaries={stageInputTokenSummaries}
          stageTokenCalibrationSummaries={stageTokenCalibrationSummaries}
          contextWarnings={contextWarnings}
          memberScoreTuning={memberScoreTuning}
          memberScoreRecommendationDistance={memberScoreRecommendationDistance}
          canPreviewMemberScorePolicy={Boolean(memberScoreTuning && normalizedWorkdir)}
          isPreviewMemberScorePolicyPending={previewMemberScorePolicyMutation.isPending}
          onPreviewMemberScorePolicy={() => {
            if (!memberScoreTuning) {
              return;
            }
            previewMemberScorePolicyMutation.mutate(memberScoreTuning.recommended);
          }}
          canApproveMemberScorePolicy={Boolean(memberScoreTuning && normalizedWorkdir)}
          isApproveMemberScorePolicyPending={approveMemberScorePolicyMutation.isPending}
          onApproveMemberScorePolicy={() => {
            if (!memberScoreTuning) {
              return;
            }
            approveMemberScorePolicyMutation.mutate(memberScoreTuning.recommended);
          }}
          canApplyMemberScorePolicy={Boolean(
            memberScoreTuning &&
            normalizedWorkdir &&
            memberScorePolicyApproveResult?.approvalId,
          )}
          isApplyMemberScorePolicyPending={applyMemberScorePolicyMutation.isPending}
          onApplyMemberScorePolicy={() => {
            if (!memberScoreTuning || !memberScorePolicyApproveResult?.approvalId) {
              return;
            }
            applyMemberScorePolicyMutation.mutate({
              policy: memberScoreTuning.recommended,
              approvalId: memberScorePolicyApproveResult.approvalId,
            });
          }}
          canRollbackMemberScorePolicy={Boolean(normalizedWorkdir)}
          isRollbackMemberScorePolicyPending={rollbackMemberScorePolicyMutation.isPending}
          onRollbackMemberScorePolicy={() =>
            rollbackMemberScorePolicyMutation.mutate("dashboard one-click")
          }
          memberScorePolicyPreviewResult={memberScorePolicyPreviewResult}
          memberScorePolicyApproveResult={memberScorePolicyApproveResult}
          memberScorePolicyApplyResult={memberScorePolicyApplyResult}
          memberScorePolicyRollbackResult={memberScorePolicyRollbackResult}
          experienceStats={experienceStats}
          agentHeatmap={agentHeatmap}
          cycleCompletion={cycleCompletion}
          directiveHistory={directiveHistory}
          experienceTimeline={experienceTimeline}
        />

        {/* ── 3. 사이클 단계 ── */}
        <DashboardCycleOverview
          stages={cycleStageItems}
          onSelectStage={setFocusedStage}
          stageSummaryText={stageSummaryText}
          compoundStatusText={compoundFollowUpStatusText}
          canApplyFollowUpDraft={canApplyFollowUpDraft}
          onApplyFollowUpDraft={() => {
            if (!compoundFollowUpSuggestion?.directiveDraft) {
              setDirectiveMessage("반영할 후속 directive 초안이 아직 없습니다.");
              return;
            }

            setDirectiveInstruction(compoundFollowUpSuggestion.directiveDraft);
            setDirectiveMessage("COMPOUND 후속 제안을 지시 입력창에 반영했습니다.");
          }}
          autoFollowUpEnabled={autoFollowUpEnabled}
          canEnableAutoFollowUp={canEnableAutoFollowUp}
          autoFollowUpStopAfterCurrent={autoFollowUpStopAfterCurrentRef.current}
          onToggleAutoFollowUp={() => {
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
          autoFollowUpHintText={autoFollowUpHintText}
        />

        {/* ── 5. 승인 필요 ── */}
        <DashboardApprovalInbox items={approvalInboxItems} />

        {/* ── 6. 업무 현황 ── */}
        <DashboardTaskSection
          workTasks={workTasks}
          visibleWorkTasks={visibleWorkTasks}
          agentProgressMap={agentProgressMap}
          hasMoreWorkTasks={hasMoreWorkTasks}
          hiddenWorkTaskCount={hiddenWorkTaskCount}
          isTaskListExpanded={isTaskListExpanded}
          isPausePending={pauseTaskMutation.isPending}
          isResumePending={resumeTaskMutation.isPending}
          isRetryPending={retryTaskMutation.isPending}
          isDeletePending={deleteTaskMutation.isPending}
          onToggleTaskListExpanded={() => setIsTaskListExpanded((previous) => !previous)}
          onPauseTask={(workId) => pauseTaskMutation.mutate(workId)}
          onResumeTask={(workId) => resumeTaskMutation.mutate(workId)}
          onRetryTask={(workId) => retryTaskMutation.mutate(workId)}
          onDeleteTask={(workId) => deleteTaskMutation.mutate(workId)}
        />

        {/* ── 7. 하단 버튼 + 고급 설정 ── */}
        <DashboardAdvancedControls
          showTerminalButton={Boolean(normalizedWorkdir)}
          onOpenTerminal={() => setIsLogTerminalOpen(true)}
          shouldShowAdvancedRecoveryWarning={shouldShowAdvancedRecoveryWarning}
          isAdvancedOptionLocked={isAdvancedOptionLocked}
          executionSettingsDraft={executionSettingsDraft}
          setExecutionSettingsDraft={setExecutionSettingsDraft}
          onResetExecutionSettings={() => {
            if (!runtimeSettingsQuery.data?.execution) {
              setExecutionSettingsDraft(DEFAULT_EXECUTION_SETTINGS);
              return;
            }

            setExecutionSettingsDraft(runtimeSettingsQuery.data.execution);
          }}
          onSaveExecutionSettings={() => saveExecutionSettingsMutation.mutate(executionSettingsDraft)}
          isSaveExecutionSettingsPending={saveExecutionSettingsMutation.isPending}
          worktreeRootLabel={runtimeWorktreesQuery.data?.root || `${normalizedWorkdir}/.agentCompany/worktrees`}
          runtimeWorktreeItems={runtimeWorktreeItems}
          isRefreshingWorktrees={runtimeWorktreesQuery.isFetching}
          onRefreshWorktrees={() => {
            void runtimeWorktreesQuery.refetch();
          }}
          isDeleteAllWorktreesPending={deleteAllRuntimeWorktreesMutation.isPending}
          onDeleteAllWorktrees={() => deleteAllRuntimeWorktreesMutation.mutate()}
          isDeleteWorktreePending={deleteRuntimeWorktreeMutation.isPending}
          onDeleteWorktree={(key) => deleteRuntimeWorktreeMutation.mutate(key)}
          scalingPolicyDraft={scalingPolicyDraft}
          setScalingPolicyDraft={setScalingPolicyDraft}
          canSaveScalingPolicy={Boolean(normalizedWorkdir)}
          isSaveScalingPolicyPending={saveScalingPolicyMutation.isPending}
          onSaveScalingPolicy={() => saveScalingPolicyMutation.mutate(scalingPolicyDraft)}
          canReconcileScaling={Boolean(normalizedWorkdir && selectedGroupId)}
          isReconcileScalingPending={reconcileScalingMutation.isPending}
          onReconcileScaling={() => reconcileScalingMutation.mutate("dashboard-manual")}
          approvalActor={approvalActor}
          approvalToken={approvalToken}
          onApprovalActorChange={setApprovalActor}
          onApprovalTokenChange={setApprovalToken}
        />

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

        <DashboardFloatingActions
          completedTaskCount={completedTaskCount}
          hasUnreadReports={hasUnreadReports}
          unreadReportCount={unreadReportCount}
          onOpenReports={() => {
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
          onToggleOrganization={() => setOrgPanelOpen(!isOrgPanelOpen)}
          onToggleAddPanel={toggleAddPanel}
          addAgentPopover={
            isAddPanelOpen ? (
              <section
                className="section-card add-agent-popover"
                style={{
                  position: "absolute",
                  top: "60px",
                  right: "0",
                  zIndex: 370,
                  width: "400px",
                  maxWidth: "calc(100vw - 48px)",
                  animation: "fadeIn 0.2s ease-out",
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
            ) : null
          }
          organizationPopover={
            isOrgPanelOpen ? (
              <section
                className="section-card"
                style={{
                  position: "absolute",
                  top: "60px",
                  right: "0",
                  width: "min(1200px, 95vw)",
                  maxHeight: "calc(100vh - 100px)",
                  overflowY: "auto",
                  overscrollBehavior: "contain",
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
                    padding: "16px 20px 0 0",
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
            ) : null
          }
        />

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
