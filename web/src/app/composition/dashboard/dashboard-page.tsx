import { useEffect, useMemo, useState } from "react";
import { useLoaderData } from "react-router-dom";
import { useQuery, useQueryClient } from "@tanstack/react-query";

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
import { DashboardCanvasScene } from "@/app/composition/dashboard/dashboard-canvas-scene";
import { DashboardInsightsPanel } from "@/app/composition/dashboard/dashboard-insights-panel";
import { DashboardRuntimeOverlays } from "@/app/composition/dashboard/dashboard-runtime-overlays";
import {
  toFriendlyActivityHistoryLabel,
  toFriendlyActivityMemo,
  toFriendlyOrgLevelLabel,
  toUiErrorMessage,
  truncateMessage,
} from "@/app/composition/dashboard/dashboard-runtime-presentation";
import { DashboardAgentActivityRail } from "@/app/composition/dashboard/dashboard-agent-activity-rail";
import { DashboardExecutiveSummaryBar } from "@/app/composition/dashboard/dashboard-executive-summary-bar";
import { DashboardTaskSection } from "@/app/composition/dashboard/dashboard-task-section";
import {
  dedupeNonEmptyStrings,
} from "@/app/composition/dashboard/dashboard-storage";
import { useDashboardApprovalFlow } from "@/app/composition/dashboard/use-dashboard-approval-flow";
import { useDashboardAdvancedControls } from "@/app/composition/dashboard/use-dashboard-advanced-controls";
import { useDashboardCanvasLayout } from "@/app/composition/dashboard/use-dashboard-canvas-layout";
import { useDashboardDirectiveFlow } from "@/app/composition/dashboard/use-dashboard-directive-flow";
import { useDashboardMemberScorePolicy } from "@/app/composition/dashboard/use-dashboard-member-score-policy";
import { useDashboardOverlayPanels } from "@/app/composition/dashboard/use-dashboard-overlay-panels";
import { useDashboardReports } from "@/app/composition/dashboard/use-dashboard-reports";
import { useDashboardRuntimeActivity } from "@/app/composition/dashboard/use-dashboard-runtime-activity";
import { useDashboardRuntimeInsights } from "@/app/composition/dashboard/use-dashboard-runtime-insights";
import { useDashboardStageCoordination } from "@/app/composition/dashboard/use-dashboard-stage-coordination";
import { useDashboardRuntimeTaskControls } from "@/app/composition/dashboard/use-dashboard-runtime-task-controls";
import { useDashboardWorkTasks } from "@/app/composition/dashboard/use-dashboard-work-tasks";
import {
  listAgents,
} from "@/features/agent-management/api/agents-api";
import { listCommunicationLogs } from "@/features/communication-log/api/logs-api";
import { listGoalCards } from "@/features/goal-board/api/goals-api";
import {
  getRuntimeOrgChart,
  getRuntimeSettings,
  getRuntimeStatus,
  getRuntimeScalingPolicy,
  getRuntimeWorktrees,
} from "@/features/runtime-control/api/runtime-api";
import type { RuntimeWorktreeItem } from "@/features/runtime-control/model/runtime-types";
import { queryKeys } from "@/shared/api/query-keys";
import { useTerminalStore } from "@/shared/state/runtime-shell-store";
import { useRuntimeControlStore } from "@/shared/state/runtime-workspace-store";
import { usePageTitle } from "@/shared/ui/hooks/use-page-title";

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
  const { workdir, workdirs } = useRuntimeControlStore();
  const normalizedWorkdir = workdir.trim();
  const [selectedChiefGroupId, setSelectedChiefGroupId] = useState("");
  const [directiveMessage, setDirectiveMessage] = useState("");
  const {
    closeAddPanel,
    closeLogTerminal,
    closeOrganization,
    isAddPanelOpen,
    isLogTerminalOpen,
    isOrgPanelOpen,
    openLogTerminal,
    toggleAddPanel,
    toggleOrganization,
  } = useDashboardOverlayPanels({
    normalizedWorkdir,
    queryClient,
  });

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
  const {
    agentHeatmap,
    contextWarnings,
    cycleCompletion,
    directiveHistory,
    experienceStats,
    experienceTimeline,
    memberScoreRecommendationDistance,
    memberScoreTuning,
    nextDirectiveSuggestionText,
    stageInputTokenSummaries,
    stageTokenCalibrationSummaries,
  } = useDashboardRuntimeInsights({
    normalizedWorkdir,
  });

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
  const {
    approvalInboxItems,
    applyFollowUpDraft,
    autoFollowUpEnabled,
    autoFollowUpHintText,
    autoFollowUpStopAfterCurrent,
    canApplyFollowUpDraft,
    canEnableAutoFollowUp,
    compoundFollowUpStatusText,
    cycleStageItems,
    isAdvancedOptionLocked,
    onToggleAutoFollowUp,
    runtimeSnapshot,
    runtimeStageContext,
    setFocusedStage,
    shouldShowAdvancedRecoveryWarning,
    stageSummaryText,
  } = useDashboardStageCoordination({
    activeApprovalItemId,
    activityNowMs,
    approveInboxItem: (item) => createApprovalEventMutation.mutate(item),
    hasChiefTarget,
    isApproving: createApprovalEventMutation.isPending,
    isSubmitDirectivePending: submitDirectiveMutation.isPending,
    normalizedWorkdir,
    queryClient,
    runtimeStatus: runtimeStatusQuery.data,
    setDirectiveInstruction,
    setDirectiveMessage,
    submitDirective: submitDirectiveMutation.mutateAsync,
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

  const liveAgentCount = agentsQuery.data?.length ?? summary.agentCount;

  return (
    <div style={{ position: "relative", width: "100%", height: "100vh", overflow: "hidden" }}>
      <DashboardRuntimeOverlays
        isLogTerminalOpen={isLogTerminalOpen}
        isReportHubOpen={isReportHubOpen}
        markReportWorkIdsAsSeen={markReportWorkIdsAsSeen}
        normalizedWorkdir={normalizedWorkdir}
        onCloseLogTerminal={closeLogTerminal}
        reportHubWorkdir={reportHubWorkdir}
        reportModalTask={reportModalTask}
        reportRefetchKey={reportRefetchKey}
        reportWorkdirOptions={reportWorkdirOptions}
        setIsReportHubOpen={setIsReportHubOpen}
        setReportHubWorkdir={setReportHubWorkdir}
        setReportModalTask={setReportModalTask}
      />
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
          onApplyFollowUpDraft={applyFollowUpDraft}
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
          onOpenTerminal={openLogTerminal}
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

      <DashboardCanvasScene
        activeDragId={activeDragId}
        agentEventsMap={agentEventsMap}
        agentExecutionSummaryMap={agentExecutionSummaryMap}
        agentPositions={agentPositions}
        agentSizes={agentSizes}
        agents={agentsQuery.data ?? []}
        branchColorMap={branchColorMap}
        collisionDetection={collisionDetection}
        commandPulses={commandPulses}
        completedTaskCount={completedTaskCount}
        decreaseZoom={decreaseZoom}
        handleCanvasMouseDown={handleCanvasMouseDown}
        handleDragEnd={handleDragEnd}
        handleDragStart={handleDragStart}
        hasUnreadReports={hasUnreadReports}
        increaseZoom={increaseZoom}
        isAddPanelOpen={isAddPanelOpen}
        isOrgPanelOpen={isOrgPanelOpen}
        onCloseAddPanel={closeAddPanel}
        onCloseOrganization={closeOrganization}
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
        onToggleAddPanel={toggleAddPanel}
        onToggleOrganization={toggleOrganization}
        openWindows={openWindows}
        pan={pan}
        receivingState={receivingState}
        reportingPulses={reportingPulses}
        resetCanvasView={resetCanvasView}
        sensors={sensors}
        setCanvasContainerRef={setCanvasContainerRef}
        unreadReportCount={unreadReportCount}
        zoom={zoom}
      />
    </div>
  );
}
