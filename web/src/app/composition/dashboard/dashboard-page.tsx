import {
  DndContext,
  DragOverlay,
} from "@dnd-kit/core";
import { Suspense, lazy, useEffect, useMemo, useRef, useState } from "react";
import { useLoaderData } from "react-router-dom";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";

import {
  DashboardAdvancedControls,
} from "@/app/composition/dashboard/dashboard-advanced-controls";
import {
  DashboardApprovalInbox,
} from "@/app/composition/dashboard/dashboard-approval-inbox";
import {
  DashboardCycleOverview,
} from "@/app/composition/dashboard/dashboard-cycle-overview";
import {
  DashboardDirectiveHero,
} from "@/app/composition/dashboard/dashboard-directive-hero";
import { DashboardInsightsPanel } from "@/app/composition/dashboard/dashboard-insights-panel";
import {
  formatRelativeTime,
  formatScalingDecision,
  toFriendlyActivityHistoryLabel,
  toFriendlyActivityMemo,
  toFriendlyActivityStageLabel,
  toFriendlyOrgLevelLabel,
  toUiErrorMessage,
  truncateMessage,
} from "@/app/composition/dashboard/dashboard-runtime-presentation";
import { buildDashboardStageContext } from "@/app/composition/dashboard/dashboard-runtime-stage-context";
import {
  buildDashboardApprovalInboxItems,
  buildDashboardCycleStageItems,
  buildStageSummaryText,
} from "@/app/composition/dashboard/dashboard-stage-presentation";
import {
  STAGE_GUIDES,
  buildStageDirectiveTemplate,
  isApprovalGateBlockedItem,
} from "@/app/composition/dashboard/dashboard-stage-workflow";
import { DashboardAgentActivityRail } from "@/app/composition/dashboard/dashboard-agent-activity-rail";
import {
  ACTIVITY_HISTORY_LIMIT,
  ACTIVITY_RECENT_MS,
  CENTER_STACK_OFFSET,
  clampZoom,
  DEFAULT_AGENT_SIZE,
  SCALING_FEED_LIMIT,
} from "@/app/composition/dashboard/dashboard-defaults";
import { DashboardExecutiveSummaryBar } from "@/app/composition/dashboard/dashboard-executive-summary-bar";
import { DashboardFloatingActions } from "@/app/composition/dashboard/dashboard-floating-actions";
import { DashboardTaskSection } from "@/app/composition/dashboard/dashboard-task-section";
import { memberScorePolicyDistance } from "@/app/composition/dashboard/dashboard-member-score";
import {
  dedupeNonEmptyStrings,
} from "@/app/composition/dashboard/dashboard-storage";
import { useDashboardApprovalFlow } from "@/app/composition/dashboard/use-dashboard-approval-flow";
import { useDashboardAdvancedControls } from "@/app/composition/dashboard/use-dashboard-advanced-controls";
import { useDashboardAutoFollowUp } from "@/app/composition/dashboard/use-dashboard-auto-follow-up";
import { useDashboardCanvasLayout } from "@/app/composition/dashboard/use-dashboard-canvas-layout";
import { useDashboardDirectiveFlow } from "@/app/composition/dashboard/use-dashboard-directive-flow";
import { useDashboardMemberScorePolicy } from "@/app/composition/dashboard/use-dashboard-member-score-policy";
import { useDashboardReports } from "@/app/composition/dashboard/use-dashboard-reports";
import { useDashboardRuntimeTaskControls } from "@/app/composition/dashboard/use-dashboard-runtime-task-controls";
import { useDashboardWorkTasks } from "@/app/composition/dashboard/use-dashboard-work-tasks";
import {
  listAgents,
} from "@/features/agent-management/api/agents-api";
import { AgentCharacterCard } from "@/features/agent-management/ui/agent-character-card";
import { AgentConnectionMap } from "@/features/agent-management/ui/agent-connection-map";
import { AgentWindow } from "@/features/agent-management/ui/agent-window";
import { listCommunicationLogs } from "@/features/communication-log/api/logs-api";
import { listGoalCards } from "@/features/goal-board/api/goals-api";
import {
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
  getRuntimeScalingPolicy,
  getRuntimeScalingStatus,
  getRuntimeWorktrees,
  getRuntimeWebSocketUrl,
} from "@/features/runtime-control/api/runtime-api";
import type {
  AgentHeatmap,
  CycleCompletion,
  DirectiveHistory,
  ExperienceStats,
  ExperienceTimeline,
  NextDirectiveSuggestion,
  RuntimeEvent,
  RuntimeMemberScorePolicy,
  RuntimeScalingStatus,
  RuntimeSnapshot,
  RuntimeSocketMessage,
  RuntimeWorktreeItem,
} from "@/features/runtime-control/model/runtime-types";
import { type ExecutionStage } from "@/features/runtime-control/model/runtime-stage";
import { RuntimeLogTerminal } from "@/features/runtime-control/ui/runtime-log-terminal";
import { ReportsHubModal } from "@/features/runtime-control/ui/reports-hub-modal";
import { WorkReportModal } from "@/features/runtime-control/ui/work-report-modal";
import { queryKeys } from "@/shared/api/query-keys";
import { useTerminalStore } from "@/shared/state/runtime-shell-store";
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
  const { workdir, workdirs } = useRuntimeControlStore();
  const normalizedWorkdir = workdir.trim();
  const [activityNowMs, setActivityNowMs] = useState(() => Date.now());
  const [selectedChiefGroupId, setSelectedChiefGroupId] = useState("");
  const [directiveMessage, setDirectiveMessage] = useState("");
  const [focusedStage, setFocusedStage] = useState<ExecutionStage>("PLAN");
  const [scalingFeed, setScalingFeed] = useState<ScalingFeedItem[]>([]);

  const [agentActivityMap, setAgentActivityMap] = useState<Record<string, RuntimeEvent>>({});
  const [agentActivityHistoryMap, setAgentActivityHistoryMap] = useState<Record<string, RuntimeEvent[]>>({});
  const [reportingPulses, setReportingPulses] = useState<Array<{ from: string; to: string; id: string }>>([]);
  const [commandPulses, setCommandPulses] = useState<Array<{ from: string; to: string; id: string }>>([]);
  const [receivingState, setReceivingState] = useState<Record<string, boolean>>({});
  // Phase 60: per-agent progress percent from WORK stdout (workId -> pct)
  const [agentProgressMap, setAgentProgressMap] = useState<Record<string, number>>({});
  const previousActivityRef = useRef<Record<string, boolean>>({});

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
    registerAgentAliases,
    agentBusy,
  } = useTerminalStore();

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
  const {
    activeDragId,
    agentPositions,
    agentSizes,
    collisionDetection,
    decreaseZoom,
    handleCanvasMouseDown,
    handleDragEnd,
    handleDragStart,
    increaseZoom,
    openWindows,
    pan,
    resetCanvasView,
    sensors,
    setCanvasContainerRef,
    zoom,
  } = useDashboardCanvasLayout({
    normalizedWorkdir,
    agents: agentsQuery.data,
    queryClient,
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
  const {
    currentSeenReportWorkIds,
    incrementReportRefetchKey,
    isReportHubOpen,
    markReportWorkIdsAsSeen,
    reportHubWorkdir,
    reportModalTask,
    reportRefetchKey,
    setIsReportHubOpen,
    setReportHubWorkdir,
    setReportModalTask,
  } = useDashboardReports({
    normalizedWorkdir,
    reportWorkdirOptions,
  });
  const nextDirectiveSuggestionText =
    nextDirectiveSuggestion?.hasSuggestion
      ? nextDirectiveSuggestion.suggestedNextDirective ?? null
      : null;

  const {
    canSubmitSimpleDraft,
    directiveComplexityWarning,
    directiveInstruction,
    directiveInstructionTrimmed,
    directivePriority,
    directiveRiskLevel,
    directiveSubmitDisabled,
    draftDirectiveMutation,
    handleDirectiveHeroSubmit,
    handleDirectiveInstructionChange,
    handleDirectiveModeChange,
    handleRegenerateSimpleDraft,
    handleScopeReviewedChange,
    handleSimpleDraftGoalChange,
    handleSimpleDraftNonGoalsChange,
    handleSimpleDraftTargetFilesChange,
    handleSimpleDraftVerificationCommandsChange,
    handleVerificationReviewedChange,
    hasSimpleDraftReady,
    isSimpleDirectiveMode,
    setDirectiveInstruction,
    setDirectiveOperatingMode,
    setDirectivePriority,
    setDirectiveRiskLevel,
    simpleDirectiveDraft,
    simpleDirectiveDraftEdit,
    simpleDraftChecklist,
    submitDirectiveMutation,
  } = useDashboardDirectiveFlow({
    normalizedWorkdir,
    hasChiefTarget,
    queryClient,
    selectedGroupId,
    setDirectiveMessage,
    toUiErrorMessage,
  });

  const {
    applyMemberScorePolicyMutation,
    approveMemberScorePolicyMutation,
    memberScorePolicyApplyResult,
    memberScorePolicyApproveResult,
    memberScorePolicyPreviewResult,
    memberScorePolicyRollbackResult,
    previewMemberScorePolicyMutation,
    rollbackMemberScorePolicyMutation,
  } = useDashboardMemberScorePolicy({
    normalizedWorkdir,
    queryClient,
    setDirectiveMessage,
    toUiErrorMessage,
  });

  const {
    deleteAllRuntimeWorktreesMutation,
    deleteRuntimeWorktreeMutation,
    executionSettingsDraft,
    reconcileScalingMutation,
    resetExecutionSettingsDraft,
    saveExecutionSettingsMutation,
    saveScalingPolicyMutation,
    scalingPolicyDraft,
    setExecutionSettingsDraft,
    setScalingPolicyDraft,
  } = useDashboardAdvancedControls({
    normalizedWorkdir,
    queryClient,
    runtimeSettings: runtimeSettingsQuery.data,
    scalingPolicyResponse: scalingPolicyQuery.data,
    selectedGroupId,
    workdirs,
    setDirectiveMessage,
    toUiErrorMessage,
  });

  const {
    activeApprovalItemId,
    approvalActor,
    approvalToken,
    createApprovalEventMutation,
    setApprovalActor,
    setApprovalToken,
  } = useDashboardApprovalFlow({
    normalizedWorkdir,
    orgChart: orgChartQuery.data,
    queryClient,
    selectedGroupId,
    setDirectiveMessage,
    toUiErrorMessage,
  });

  const {
    deleteTaskMutation,
    pauseRuntimeMutation,
    pauseTaskMutation,
    resumeRuntimeMutation,
    resumeTaskMutation,
    retryTaskMutation,
    runtimePaused,
  } = useDashboardRuntimeTaskControls({
    normalizedWorkdir,
    queryClient,
    setDirectiveMessage,
    toUiErrorMessage,
  });


  useEffect(() => {
    if (!normalizedWorkdir) {
      setSelectedChiefGroupId("");
      setScalingFeed([]);
      setDirectiveMessage("");
      return;
    }

    if (orgChartQuery.data?.operatingMode) {
      setDirectiveOperatingMode(orgChartQuery.data.operatingMode);
    }
  }, [normalizedWorkdir, orgChartQuery.data, selectedChiefGroupId]);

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
          incrementReportRefetchKey();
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

  const runtimeStageContext = useMemo(
    () => buildDashboardStageContext(runtimeSnapshot),
    [runtimeSnapshot],
  );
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

  const {
    autoFollowUpEnabled,
    autoFollowUpHintText,
    autoFollowUpStopAfterCurrent,
    canApplyFollowUpDraft,
    canEnableAutoFollowUp,
    compoundFollowUpStatusText,
    compoundFollowUpSuggestion,
    onToggleAutoFollowUp,
  } = useDashboardAutoFollowUp({
    normalizedWorkdir,
    hasChiefTarget,
    runtimeSnapshot,
    runtimeStageContext,
    isSubmitDirectivePending: submitDirectiveMutation.isPending,
    submitDirective: submitDirectiveMutation.mutateAsync,
    setDirectiveMessage,
  });

  const {
    activeExecutionMessage,
    completedWorkTasks,
    completedTaskCount,
    hasMoreWorkTasks,
    hasUnreadReports,
    hiddenWorkTaskCount,
    inProgressTaskCount,
    isTaskListExpanded,
    setIsTaskListExpanded,
    unreadReportCount,
    visibleWorkTasks,
    workTasks,
  } = useDashboardWorkTasks({
    runtimeSnapshot,
    currentSeenReportWorkIds,
  });

  useEffect(() => {
    if (runtimeStageContext.currentStage) {
      setFocusedStage(runtimeStageContext.currentStage);
    }
  }, [runtimeStageContext.currentStage]);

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
  const cycleStageItems = useMemo(
    () => buildDashboardCycleStageItems(runtimeStageContext),
    [runtimeStageContext],
  );
  const stageSummaryText = buildStageSummaryText(runtimeStageContext.stageSummary);
  const approvalInboxItems = useMemo(
    () =>
      buildDashboardApprovalInboxItems({
        inbox: runtimeStageContext.inbox,
        activeStatus: runtimeStageContext.activeStatus,
        activityNowMs,
        activeApprovalItemId,
        isApproving: createApprovalEventMutation.isPending,
        onDraftDirective: (directiveTemplate, item) => {
          setDirectiveInstruction(directiveTemplate);
          setDirectiveMessage(`${item.workId} 대응 지시 템플릿을 입력했습니다.`);
        },
        onApprove: (item) => createApprovalEventMutation.mutate(item),
      }),
    [
      runtimeStageContext.inbox,
      runtimeStageContext.activeStatus,
      activityNowMs,
      activeApprovalItemId,
      createApprovalEventMutation,
    ],
  );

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
          onScopeReviewedChange={handleScopeReviewedChange}
          onVerificationReviewedChange={handleVerificationReviewedChange}
          onRegenerateSimpleDraft={handleRegenerateSimpleDraft}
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
          autoFollowUpStopAfterCurrent={autoFollowUpStopAfterCurrent}
          onToggleAutoFollowUp={onToggleAutoFollowUp}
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
          onResetExecutionSettings={resetExecutionSettingsDraft}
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
        ref={setCanvasContainerRef}
        onMouseDown={handleCanvasMouseDown}
        style={{ width: "100%", height: "100%", position: "absolute", top: 0, left: 0 }}
      >
                        <DndContext 
                          sensors={sensors} 
                          collisionDetection={collisionDetection}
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
          <button className="button secondary" style={{ padding: "4px 8px" }} onClick={increaseZoom}>+</button>
          <button className="button secondary" style={{ padding: "4px 8px" }} onClick={decreaseZoom}>-</button>
          <button className="button secondary" style={{ padding: "4px 8px" }} onClick={resetCanvasView}>초기화</button>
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
