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
  toFriendlyActivityHistoryLabel,
  toFriendlyActivityMemo,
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
import { useDashboardRuntimeActivity } from "@/app/composition/dashboard/use-dashboard-runtime-activity";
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
} from "@/features/runtime-control/api/runtime-api";
import type {
  AgentHeatmap,
  CycleCompletion,
  DirectiveHistory,
  ExperienceStats,
  ExperienceTimeline,
  NextDirectiveSuggestion,
  RuntimeMemberScorePolicy,
  RuntimeScalingStatus,
  RuntimeSnapshot,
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
  const [selectedChiefGroupId, setSelectedChiefGroupId] = useState("");
  const [directiveMessage, setDirectiveMessage] = useState("");
  const [focusedStage, setFocusedStage] = useState<ExecutionStage>("PLAN");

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
  const {
    activityNowMs,
    agentEventsMap,
    agentExecutionSnapshots,
    agentExecutionSummaryMap,
    agentProgressMap,
    branchColorMap,
    commandPulses,
    executionStatusCounts,
    receivingState,
    reportingPulses,
  } = useDashboardRuntimeActivity({
    normalizedWorkdir,
    agents: agentsQuery.data,
    agentBusy,
    queryClient,
    incrementReportRefetchKey,
    setDirectiveMessage,
    setSelectedChiefGroupId,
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
