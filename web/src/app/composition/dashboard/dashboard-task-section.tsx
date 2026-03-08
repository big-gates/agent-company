import type { WorkTask } from "@/features/runtime-control/model/runtime-types";
import {
  assessCodeChangeOnlyTask,
  isCompletedTaskStatus,
} from "@/features/runtime-control/model/runtime-stage";

type TaskStatusMeta = {
  label: string;
  color: string;
  icon: string;
};

type ExecutionModeMeta = {
  label: string;
  color: string;
};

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

interface DashboardTaskSectionProps {
  workTasks: WorkTask[];
  visibleWorkTasks: WorkTask[];
  agentProgressMap: Record<string, number>;
  hasMoreWorkTasks: boolean;
  hiddenWorkTaskCount: number;
  isTaskListExpanded: boolean;
  isPausePending: boolean;
  isResumePending: boolean;
  isRetryPending: boolean;
  isDeletePending: boolean;
  onToggleTaskListExpanded: () => void;
  onPauseTask: (workId: string) => void;
  onResumeTask: (workId: string) => void;
  onRetryTask: (workId: string) => void;
  onDeleteTask: (workId: string) => void;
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

function resolveTaskStatusMeta(task: WorkTask): TaskStatusMeta {
  const normalizedTaskStatus = task.status.trim().toLowerCase();
  const isDone = isCompletedTaskStatus(task.status);
  const isPaused = task.status === "paused";
  const isBlocked = normalizedTaskStatus === "blocked";

  if (isDone) {
    return { label: "완료", color: "#4ade80", icon: "✓" };
  }

  if (isPaused) {
    return { label: "정지됨", color: "#94a3b8", icon: "⏸" };
  }

  if (isBlocked) {
    return { label: "차단됨", color: "#f87171", icon: "⛔" };
  }

  if (normalizedTaskStatus === "plan" || normalizedTaskStatus === "planning") {
    return { label: "기획 중", color: "#60a5fa", icon: "🗺" };
  }

  if (normalizedTaskStatus === "work" || normalizedTaskStatus === "working") {
    return { label: "실행 중", color: "#34d399", icon: "⚡" };
  }

  if (normalizedTaskStatus === "review" || normalizedTaskStatus === "reviewing") {
    return { label: "검토 중", color: "#f59e0b", icon: "🔍" };
  }

  if (normalizedTaskStatus === "compound" || normalizedTaskStatus === "compounding") {
    return { label: "통합 중", color: "#a78bfa", icon: "🔗" };
  }

  if (normalizedTaskStatus === "solo_executing") {
    return { label: "Solo 실행", color: "#22d3ee", icon: "⚡" };
  }

  return { label: task.status.toUpperCase(), color: "#94a3b8", icon: "◎" };
}

function resolveExecutionModeMeta(task: WorkTask): ExecutionModeMeta | null {
  if (task.executionMode === "solo") {
    return { label: "Solo", color: "#22d3ee" };
  }

  if (task.executionMode === "standard") {
    return { label: "Standard", color: "#60a5fa" };
  }

  if (task.executionMode === "full") {
    return { label: "Full", color: "#a78bfa" };
  }

  return null;
}

export function DashboardTaskSection({
  workTasks,
  visibleWorkTasks,
  agentProgressMap,
  hasMoreWorkTasks,
  hiddenWorkTaskCount,
  isTaskListExpanded,
  isPausePending,
  isResumePending,
  isRetryPending,
  isDeletePending,
  onToggleTaskListExpanded,
  onPauseTask,
  onResumeTask,
  onRetryTask,
  onDeleteTask,
}: DashboardTaskSectionProps) {
  return (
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
            const isDone = isCompletedTaskStatus(task.status);
            const isPaused = task.status === "paused";
            const normalizedTaskStatus = task.status.trim().toLowerCase();
            const isBlocked = normalizedTaskStatus === "blocked";
            const isInProgress = [
              "working",
              "work",
              "in-progress",
              "reviewing",
              "review",
              "compounding",
              "solo_executing",
            ].includes(normalizedTaskStatus);
            const statusMeta = resolveTaskStatusMeta(task);
            const executionModeMeta = resolveExecutionModeMeta(task);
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
                          {codeChangePolicyAssessment.isCompliant ? "COMPLIANT" : "범위 보강 필요"}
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
                        disabled={isRetryPending}
                        onClick={() => onRetryTask(task.workId)}
                      >
                        ↻ 재시도
                      </button>
                    ) : !isPaused ? (
                      <button
                        type="button"
                        className="ceo-btn-ghost"
                        disabled={isPausePending}
                        onClick={() => onPauseTask(task.workId)}
                      >
                        ⏸ 일시정지
                      </button>
                    ) : (
                      <button
                        type="button"
                        className="ceo-btn-ghost"
                        disabled={isResumePending}
                        onClick={() => onResumeTask(task.workId)}
                      >
                        ▶ 재개
                      </button>
                    )}
                    <button
                      type="button"
                      className="ceo-btn-danger"
                      disabled={isDeletePending || isInProgress}
                      title={isInProgress ? "실행 중 업무는 먼저 일시정지하세요" : undefined}
                      onClick={() => {
                        if (!confirm(`정말 삭제하시겠습니까?\n\n${task.workId}`)) {
                          return;
                        }

                        onDeleteTask(task.workId);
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
              onClick={onToggleTaskListExpanded}
            >
              {isTaskListExpanded ? "접기" : `더보기 (${hiddenWorkTaskCount}개)`}
            </button>
          )}
        </div>
      )}
    </section>
  );
}
