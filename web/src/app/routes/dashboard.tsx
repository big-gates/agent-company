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
import { useEffect, useMemo, useRef, useState } from "react";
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
import { AgentCreateForm } from "@/features/agent-management/ui/agent-create-form";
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
  getRuntimeAgentGuidelines,
  getRuntimeOrgChart,
  getRuntimeSettings,
  getRuntimeStatus,
  getRuntimeScalingPolicy,
  getRuntimeScalingStatus,
  recordRuntimeUserApproval,
  reconcileRuntimeScaling,
  saveRuntimeSettings,
  saveRuntimeScalingPolicy,
  submitRuntimeDirective,
  validateRuntimeApproval,
  getRuntimeWebSocketUrl,
  pauseTask,
  resumeTask,
  deleteTask,
} from "@/features/runtime-control/api/runtime-api";
import type {
  CycleReport,
  RuntimeEvent,
  RuntimeExecutionSettings,
  RuntimeOperatingMode,
  RuntimeRiskLevel,
  RuntimeScalingPolicy,
  RuntimeScalingStatus,
  RuntimeSnapshot,
  RuntimeSocketMessage,
  WorkTask,
} from "@/features/runtime-control/model/runtime-types";
import { RuntimeLogTerminal } from "@/features/runtime-control/ui/runtime-log-terminal";
import { useRuntimeControlStore } from "@/features/runtime-control/store/runtime-control-store";
import { queryKeys } from "@/shared/api/query-keys";
import { usePageTitle } from "@/shared/ui/hooks/use-page-title";

import { OrganizationPage } from "@/features/organization/routes/organization-page";

const MIN_ZOOM = 0.1;
const MAX_ZOOM = 3;
const DEFAULT_AGENT_SIZE: ElementSize = { width: 453, height: 553 };
const CENTER_STACK_OFFSET = 24;
const ACTIVITY_RECENT_MS = 45_000;
const ACTIVITY_HISTORY_LIMIT = 5;
const SCALING_FEED_LIMIT = 18;
const EXECUTION_STAGES = ["PLAN", "WORK", "REVIEW", "COMPOUND"] as const;

const DEFAULT_SCALING_POLICY: RuntimeScalingPolicy = {
  minMembers: 1,
  maxMembers: 6,
  targetThroughputPerMember: 2,
  evaluationIntervalSec: 60,
  cooldownSec: 600,
};

const DEFAULT_EXECUTION_SETTINGS: RuntimeExecutionSettings = {
  cliTimeoutMs: 3_600_000,
  directiveAutoApprove: false,
  codexExtraArgs: "",
  claudeExtraArgs: "",
  geminiExtraArgs: "",
};

const APPROVAL_USER_ID_KEY = "agent-company.approval.user-id";
const APPROVAL_USER_TOKEN_KEY = "agent-company.approval.user-token";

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
    operatingMode: "governed",
    riskLevel: stream === "stderr" ? "high" : "unknown",
    policyHash: "unknown",
    message: message.payload.content,
    source: "runtime:agent_stream",
  };
}

type AgentExecutionStatus = "busy" | "active" | "warning" | "idle";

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

type ExecutionStage = (typeof EXECUTION_STAGES)[number];
type ExecutionStageStatus = "done" | "current" | "pending";
type StageInboxLevel = "critical" | "attention" | "info";

type StageInboxItem = {
  id: string;
  stage: ExecutionStage | "BLOCKED";
  level: StageInboxLevel;
  workId: string;
  title: string;
  reason: string;
  updatedAt: string;
  fromStage?: string;
  toStage?: string;
  transitionKey?: string;
  requiresUserApproval?: boolean;
};

type StageTransition = {
  fromStage: string;
  toStage: string;
  transitionKey: string;
};

function buildTransitionKey(fromStage: string, toStage: string) {
  return `${fromStage}->${toStage}`;
}

function parseTransitionKey(transitionKey: string): StageTransition | null {
  const [fromStage, toStage] = transitionKey.split("->");
  if (!fromStage || !toStage) {
    return null;
  }

  return {
    fromStage,
    toStage,
    transitionKey: buildTransitionKey(fromStage, toStage),
  };
}

function inferDefaultTransition(stage: ExecutionStage): StageTransition | null {
  if (stage === "PLAN") {
    return {
      fromStage: "PLAN",
      toStage: "WORK",
      transitionKey: "PLAN->WORK",
    };
  }
  if (stage === "REVIEW") {
    return {
      fromStage: "REVIEW",
      toStage: "COMPOUND",
      transitionKey: "REVIEW->COMPOUND",
    };
  }
  if (stage === "COMPOUND") {
    return {
      fromStage: "COMPOUND",
      toStage: "CYCLE_END",
      transitionKey: "COMPOUND->CYCLE_END",
    };
  }
  if (stage === "WORK") {
    return {
      fromStage: "WORK",
      toStage: "REVIEW",
      transitionKey: "WORK->REVIEW",
    };
  }

  return null;
}

function extractTransitionKeyFromReason(reason: string) {
  const matched = reason.toUpperCase().match(/([A-Z_]+->[A-Z_]+)/);
  return matched?.[1] ?? null;
}

function resolveInboxTransition(item: StageInboxItem): StageTransition | null {
  if (item.transitionKey) {
    return parseTransitionKey(item.transitionKey);
  }

  if (item.fromStage && item.toStage) {
    return {
      fromStage: item.fromStage,
      toStage: item.toStage,
      transitionKey: buildTransitionKey(item.fromStage, item.toStage),
    };
  }

  if (item.stage !== "BLOCKED") {
    return inferDefaultTransition(item.stage);
  }

  return null;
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

function normalizeExecutionStage(value: unknown): ExecutionStage | null {
  if (typeof value !== "string") {
    return null;
  }

  const normalized = value.trim().toUpperCase();
  if (normalized === "ADDITIONAL_WORK") {
    return "WORK";
  }

  if (
    normalized === "PLAN" ||
    normalized === "WORK" ||
    normalized === "REVIEW" ||
    normalized === "COMPOUND"
  ) {
    return normalized;
  }

  return null;
}

function resolveStageFromTaskStatus(value: unknown): ExecutionStage | null {
  if (typeof value !== "string") {
    return null;
  }

  const normalized = value.trim().toLowerCase();
  if (["pending", "planning", "draft", "planned"].includes(normalized)) {
    return "PLAN";
  }
  if (["working", "work", "in-progress"].includes(normalized)) {
    return "WORK";
  }
  if (["review", "reviewing"].includes(normalized)) {
    return "REVIEW";
  }
  if (["done", "completed", "compound", "archived"].includes(normalized)) {
    return "COMPOUND";
  }

  return null;
}

function buildStageProgress(
  currentStage: ExecutionStage | null,
): Record<ExecutionStage, ExecutionStageStatus> {
  const fallback: Record<ExecutionStage, ExecutionStageStatus> = {
    PLAN: "pending",
    WORK: "pending",
    REVIEW: "pending",
    COMPOUND: "pending",
  };
  if (!currentStage) {
    return fallback;
  }

  const currentIndex = EXECUTION_STAGES.indexOf(currentStage);
  return {
    PLAN: currentIndex > 0 ? "done" : currentIndex === 0 ? "current" : "pending",
    WORK: currentIndex > 1 ? "done" : currentIndex === 1 ? "current" : "pending",
    REVIEW: currentIndex > 2 ? "done" : currentIndex === 2 ? "current" : "pending",
    COMPOUND: currentIndex > 3 ? "done" : currentIndex === 3 ? "current" : "pending",
  };
}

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
- 목표/범위/비범위를 확정하고 DoD 3개를 명시해줘.
- 리스크(low/high)와 승인 필요 조건을 함께 보고해줘.`;
  }

  if (stage === "WORK") {
    return `[WORK] ${title}
- workId: ${workRef}
- 실제 구현/수정 작업을 진행하고 변경 파일 목록을 보고해줘.
- 실행한 검증 명령과 결과를 증빙으로 남겨줘.
- 차단 이슈가 있으면 원인/대안/요청사항을 명확히 보고해줘.`;
  }

  if (stage === "REVIEW") {
    return `[REVIEW] ${title}
- workId: ${workRef}
- 변경 결과를 품질/회귀/리스크 관점으로 검토해줘.
- 승인 가능 여부와 필요한 추가작업을 분리해서 보고해줘.
- 승인 시 COMPOUND에 남길 표준 자산 항목을 제안해줘.`;
  }

  return `[COMPOUND] ${title}
- workId: ${workRef}
- 이번 사이클의 핵심 결과를 재사용 가능한 가이드로 정리해줘.
- 반복 방지 액션 1개와 다음 사이클 입력 1개를 제안해줘.`;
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

function toUiErrorMessage(error: unknown, fallback: string) {
  if (error instanceof Error && error.message.trim()) {
    return error.message;
  }

  return fallback;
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

// 마크다운을 간단히 렌더링하는 헬퍼 (외부 라이브러리 불필요)
function renderMarkdownLine(line: string, idx: number) {
  if (line.startsWith("## ")) {
    return <h3 key={idx} style={{ fontSize: "13px", fontWeight: "800", color: "#e2e8f0", margin: "16px 0 6px", letterSpacing: "-0.3px" }}>{line.slice(3)}</h3>;
  }
  if (line.startsWith("# ")) {
    return <h2 key={idx} style={{ fontSize: "15px", fontWeight: "800", color: "#f1f5f9", margin: "0 0 12px", letterSpacing: "-0.5px" }}>{line.slice(2)}</h2>;
  }
  if (line.startsWith("---")) {
    return <hr key={idx} style={{ border: "none", borderTop: "1px solid rgba(255,255,255,0.08)", margin: "12px 0" }} />;
  }
  if (line.startsWith("- ") || line.startsWith("* ")) {
    const content = line.slice(2);
    return (
      <div key={idx} style={{ display: "flex", gap: "8px", marginBottom: "4px" }}>
        <span style={{ color: "#60a5fa", flexShrink: 0, marginTop: "1px" }}>•</span>
        <span style={{ fontSize: "12px", color: "#cbd5e1", lineHeight: 1.6 }}>{formatInlineMarkdown(content)}</span>
      </div>
    );
  }
  if (line.trim() === "") {
    return <div key={idx} style={{ height: "6px" }} />;
  }
  return <p key={idx} style={{ fontSize: "12px", color: "#cbd5e1", lineHeight: 1.7, margin: "0 0 4px" }}>{formatInlineMarkdown(line)}</p>;
}

function formatInlineMarkdown(text: string) {
  // 굵게(**...**) 처리
  const parts = text.split(/\*\*(.+?)\*\*/g);
  return parts.map((part, i) =>
    i % 2 === 1
      ? <strong key={i} style={{ color: "#f1f5f9", fontWeight: "700" }}>{part}</strong>
      : part
  );
}

function WorkReportModal({
  workId,
  workdir,
  taskTitle,
  refetchKey,
  onClose,
}: {
  workId: string;
  workdir: string;
  taskTitle: string;
  refetchKey: number;
  onClose: () => void;
}) {
  const [report, setReport] = useState<CycleReport | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const pollTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  const fetchReport = useRef((cancelled: { value: boolean }) => {
    getCycleReport(workdir, workId).then((r) => {
      if (cancelled.value) return;
      setReport(r);
      setLoading(false);
      // 보고서가 아직 없으면 2초 뒤 자동 재시도 (모달이 열려 있는 동안 계속)
      if (!r.hasReport) {
        pollTimerRef.current = setTimeout(() => {
          if (!cancelled.value) fetchReport.current(cancelled);
        }, 2000);
      }
    }).catch((err) => {
      if (cancelled.value) return;
      setError(String(err));
      setLoading(false);
    });
  });

  // workId / workdir 변경 시 초기 로드
  useEffect(() => {
    const cancelled = { value: false };
    if (pollTimerRef.current) clearTimeout(pollTimerRef.current);
    setLoading(true);
    setError(null);
    fetchReport.current(cancelled);
    return () => {
      cancelled.value = true;
      if (pollTimerRef.current) clearTimeout(pollTimerRef.current);
    };
  }, [workId, workdir]);

  // [cycle-summary] 저장 완료 WebSocket 신호 → 즉시 재조회
  useEffect(() => {
    if (refetchKey === 0) return;
    const cancelled = { value: false };
    if (pollTimerRef.current) clearTimeout(pollTimerRef.current);
    setLoading(true);
    fetchReport.current(cancelled);
    return () => { cancelled.value = true; };
  }, [refetchKey]);

  // YAML 프론트매터 제거
  const bodyContent = (() => {
    if (!report?.content) return "";
    if (report.content.startsWith("---")) {
      const parts = report.content.split("---");
      return parts.slice(2).join("---").trim();
    }
    return report.content;
  })();

  const lines = bodyContent.split("\n");

  return (
    <div
      style={{
        position: "fixed",
        inset: 0,
        zIndex: 9000,
        display: "flex",
        alignItems: "center",
        justifyContent: "center",
        background: "rgba(2,6,23,0.85)",
        backdropFilter: "blur(8px)",
        padding: "24px",
      }}
      onClick={(e) => { if (e.target === e.currentTarget) onClose(); }}
    >
      <div style={{
        width: "100%",
        maxWidth: "680px",
        maxHeight: "85vh",
        background: "rgba(15,23,42,0.98)",
        border: "1px solid rgba(255,255,255,0.1)",
        borderRadius: "20px",
        display: "flex",
        flexDirection: "column",
        boxShadow: "0 25px 80px rgba(0,0,0,0.7), 0 0 0 1px rgba(99,102,241,0.2)",
        overflow: "hidden",
      }}>
        {/* 헤더 */}
        <div style={{
          padding: "20px 24px",
          borderBottom: "1px solid rgba(255,255,255,0.07)",
          background: "linear-gradient(135deg, rgba(99,102,241,0.15), rgba(139,92,246,0.08))",
          display: "flex",
          justifyContent: "space-between",
          alignItems: "flex-start",
          flexShrink: 0,
        }}>
          <div>
            <div style={{ display: "flex", alignItems: "center", gap: "10px", marginBottom: "6px" }}>
              <span style={{ fontSize: "20px" }}>📋</span>
              <span style={{ fontSize: "11px", fontWeight: "700", color: "#818cf8", textTransform: "uppercase", letterSpacing: "0.1em" }}>
                업무 완료 보고서
              </span>
              <span style={{
                fontSize: "10px",
                padding: "2px 8px",
                borderRadius: "20px",
                background: "rgba(74,222,128,0.15)",
                color: "#4ade80",
                fontWeight: "700",
                border: "1px solid rgba(74,222,128,0.3)",
              }}>
                완료
              </span>
            </div>
            <div style={{ fontSize: "16px", fontWeight: "800", color: "#f1f5f9", letterSpacing: "-0.4px", lineHeight: 1.3 }}>
              {report?.title || taskTitle}
            </div>
            <div style={{ fontSize: "11px", color: "#64748b", marginTop: "4px", fontFamily: "monospace" }}>
              #{workId.slice(0, 16)}
            </div>
          </div>
          <button
            onClick={onClose}
            style={{
              background: "rgba(255,255,255,0.06)",
              border: "1px solid rgba(255,255,255,0.1)",
              borderRadius: "8px",
              color: "#94a3b8",
              cursor: "pointer",
              fontSize: "16px",
              width: "32px",
              height: "32px",
              display: "flex",
              alignItems: "center",
              justifyContent: "center",
              flexShrink: 0,
            }}
          >
            ×
          </button>
        </div>

        {/* 본문 */}
        <div style={{ flex: 1, overflowY: "auto", padding: "24px" }}>
          {loading && (
            <div style={{ display: "flex", flexDirection: "column", alignItems: "center", justifyContent: "center", gap: "12px", padding: "40px 0" }}>
              <div style={{ fontSize: "28px", animation: "spin 1.5s linear infinite" }}>⏳</div>
              <div style={{ fontSize: "13px", color: "#64748b" }}>보고서 생성 중...</div>
            </div>
          )}
          {error && (
            <div style={{ padding: "16px", borderRadius: "10px", background: "rgba(239,68,68,0.1)", border: "1px solid rgba(239,68,68,0.2)", color: "#fca5a5", fontSize: "12px" }}>
              보고서를 불러오지 못했습니다: {error}
            </div>
          )}
          {!loading && !error && !report?.hasReport && (
            <div style={{ display: "flex", flexDirection: "column", alignItems: "center", justifyContent: "center", gap: "16px", padding: "40px 0" }}>
              <div style={{ fontSize: "32px" }}>⏱️</div>
              <div style={{ fontSize: "14px", fontWeight: "600", color: "#94a3b8" }}>보고서 작성 중</div>
              <div style={{ fontSize: "12px", color: "#475569", textAlign: "center" }}>
                에이전트들이 업무 결과를 정리하고 있습니다.<br />잠시 후 자동으로 갱신됩니다.
              </div>
            </div>
          )}
          {!loading && !error && report?.hasReport && (
            <div>
              {lines.map((line, idx) => renderMarkdownLine(line, idx))}
            </div>
          )}
        </div>

        {/* 푸터 */}
        {report?.hasReport && (
          <div style={{
            padding: "14px 24px",
            borderTop: "1px solid rgba(255,255,255,0.06)",
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
            flexShrink: 0,
            background: "rgba(15,23,42,0.6)",
          }}>
            <span style={{ fontSize: "10px", color: "#475569", fontFamily: "monospace" }}>
              {report.fileName}
            </span>
            <button
              onClick={onClose}
              style={{
                padding: "8px 20px",
                borderRadius: "8px",
                background: "rgba(99,102,241,0.2)",
                border: "1px solid rgba(99,102,241,0.4)",
                color: "#a5b4fc",
                fontSize: "12px",
                fontWeight: "700",
                cursor: "pointer",
              }}
            >
              확인
            </button>
          </div>
        )}
      </div>
    </div>
  );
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
  const [directivePriority, setDirectivePriority] = useState<"low" | "medium" | "high">("high");
  const [directiveRiskLevel, setDirectiveRiskLevel] = useState<RuntimeRiskLevel>("low");
  const [directiveOperatingMode, setDirectiveOperatingMode] =
    useState<RuntimeOperatingMode>("governed");
  const [directiveMessage, setDirectiveMessage] = useState("");
  const [activeExecutionMessage, setActiveExecutionMessage] = useState("");
  const [focusedStage, setFocusedStage] = useState<ExecutionStage>("PLAN");
  const [scalingFeed, setScalingFeed] = useState<ScalingFeedItem[]>([]);
  const [scalingPolicyDraft, setScalingPolicyDraft] =
    useState<RuntimeScalingPolicy>(DEFAULT_SCALING_POLICY);
  const [executionSettingsDraft, setExecutionSettingsDraft] =
    useState<RuntimeExecutionSettings>(DEFAULT_EXECUTION_SETTINGS);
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
  const [reportModalTask, setReportModalTask] = useState<{ workId: string; title: string } | null>(null);
  const [reportRefetchKey, setReportRefetchKey] = useState(0);
  const shownReportTaskIdsRef = useRef<Set<string>>(new Set());
  const [reportingPulses, setReportingPulses] = useState<Array<{ from: string; to: string; id: string }>>([]);
  const [commandPulses, setCommandPulses] = useState<Array<{ from: string; to: string; id: string }>>([]);
  const [receivingState, setReceivingState] = useState<Record<string, boolean>>({});
  const previousActivityRef = useRef<Record<string, boolean>>({});
  const storedPositionIdsRef = useRef<Set<string>>(new Set());
  const layoutFetchSeqRef = useRef(0);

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

  const submitDirectiveMutation = useMutation({
    mutationFn: (instruction: string) =>
      submitRuntimeDirective({
        workdir: normalizedWorkdir,
        instruction,
        priority: directivePriority,
        operatingMode: directiveOperatingMode,
        riskLevel: directiveRiskLevel,
        targetChiefs: selectedGroupId
          ? orgChartQuery.data?.groups
              .filter((group) => group.groupId === selectedGroupId)
              .map((group) => group.chiefAgentId || "")
              .filter((value) => !!value)
          : undefined,
        dueBy: toDirectiveDueBy(24),
      }),
    onSuccess: (response) => {
      setDirectiveInstruction("");
      setDirectiveMessage(`Directive 등록 완료: ${response.directiveId}`);
      void queryClient.invalidateQueries({
        queryKey: queryKeys.runtime.status(normalizedWorkdir),
      });
      void queryClient.invalidateQueries({
        queryKey: queryKeys.runtime.scalingStatus(normalizedWorkdir, selectedGroupId || "none"),
      });
    },
    onError: (error) => {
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
      const requiredLevels: Array<"chief" | "lead" | "member"> =
        rule?.requiredOrgLevels.length
          ? [...rule.requiredOrgLevels]
          : ["chief"];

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
      return;
    }

    if (!selectedChiefGroupId && orgChartQuery.data?.groups.length) {
      setSelectedChiefGroupId(orgChartQuery.data.groups[0].groupId);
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

  // 페이지 로드 시 이미 완료된 태스크는 자동 모달 오픈 대상에서 제외한다.
  // (WebSocket 첫 스냅샷에서 과거 done 태스크로 모달이 뜨는 것을 방지)
  useEffect(() => {
    const tasks = runtimeStatusQuery.data?.tasks ?? [];
    for (const task of tasks) {
      if (["done", "cycle_end"].includes(task.status)) {
        shownReportTaskIdsRef.current.add(task.workId);
      }
    }
  }, [runtimeStatusQuery.data]);

  useEffect(() => {
    // workdir 변경(또는 초기화) 시 에이전트 활동 기록 초기화
    setAgentActivityMap({});
    setAgentActivityHistoryMap({});
    setScalingFeed([]);
    shownReportTaskIdsRef.current.clear();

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
          // 새로 완료된 task 감지 → 보고서 모달 자동 오픈
          const newlyDone = (parsed.payload.tasks ?? []).filter(
            (t) =>
              ["done", "cycle_end"].includes(t.status) &&
              !shownReportTaskIdsRef.current.has(t.workId),
          );
          if (newlyDone.length > 0) {
            const task = newlyDone[0]!;
            shownReportTaskIdsRef.current.add(task.workId);
            setReportModalTask({ workId: task.workId, title: task.title });
          }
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
            return parsed.payload.groups[0]!.groupId;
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
      warning: 1,
      active: 2,
      idle: 3,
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
        } else if (latestEvent && (latestEvent.level === "warning" || latestEvent.riskLevel === "high")) {
          status = "warning";
        } else if (isRecentEvent) {
          status = "active";
        }

        const statusLabelMap: Record<AgentExecutionStatus, string> = {
          busy: "실행 중",
          warning: "주의",
          active: "작업 중",
          idle: "대기",
        };

        const statusColorMap: Record<AgentExecutionStatus, string> = {
          busy: "#38bdf8",
          warning: "#fb7185",
          active: "#4ade80",
          idle: "#94a3b8",
        };

        const headline = busyRequestId
          ? "명령 실행 중"
          : latestEvent
            ? `${latestEvent.stage || "EVENT"} · ${truncateMessage(latestEvent.message || "작업 진행 업데이트")}`
            : "할당된 신규 작업 대기";
        const workRef = latestEvent?.workId || busyRequestId || "미지정";
        const detail = latestEvent
          ? `work: ${workRef} · source: ${latestEvent.source ?? "runtime"}`
          : "work: 없음";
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
        { total: 0, busy: 0, active: 0, warning: 0, idle: 0 },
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
      currentStageFromEvent ?? resolveStageFromTaskStatus(activeStatus);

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
        const rawReason = event.message || "승인 대기 상태입니다.";
        const blockedTransitionKey = extractTransitionKeyFromReason(rawReason);
        const blockedTransition = blockedTransitionKey
          ? parseTransitionKey(blockedTransitionKey)
          : null;
        const requiresUserApproval =
          blockedTransitionKey === "COMPOUND->CYCLE_END" ||
          rawReason.toLowerCase().includes("user final approval");

        inbox.push({
          id: `blocked-${workId}-${event.timestamp}`,
          stage: "BLOCKED",
          level: "critical",
          workId,
          title: event.title?.trim() || workId,
          reason: truncateMessage(rawReason, 110),
          updatedAt: event.timestamp,
          fromStage: blockedTransition?.fromStage,
          toStage: blockedTransition?.toStage,
          transitionKey: blockedTransition?.transitionKey,
          requiresUserApproval,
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
      activeStatus,
      currentStage,
      stageProgress: buildStageProgress(currentStage),
      stageSummary: latestStageEvent?.message?.trim() || "",
      inbox: inbox.slice(0, 6),
    };
  }, [runtimeSnapshot]);

  const compoundFollowUpQuery = useQuery({
    queryKey: [
      "runtime",
      "cycle-report-follow-up",
      normalizedWorkdir || "none",
      runtimeStageContext.activeWorkId || "none",
    ],
    queryFn: () =>
      getCycleReport(normalizedWorkdir, runtimeStageContext.activeWorkId),
    enabled:
      !!normalizedWorkdir &&
      runtimeStageContext.currentStage === "COMPOUND" &&
      !!runtimeStageContext.activeWorkId,
    staleTime: 5_000,
    refetchInterval:
      runtimeStageContext.currentStage === "COMPOUND" ? 10_000 : false,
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

  const workTasks: WorkTask[] = runtimeSnapshot?.tasks ?? [];

  useEffect(() => {
    if (runtimeStageContext.currentStage) {
      setFocusedStage(runtimeStageContext.currentStage);
    }
  }, [runtimeStageContext.currentStage]);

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
      {/* 작업 완료 보고서 모달 */}
      {reportModalTask && normalizedWorkdir && (
        <WorkReportModal
          workId={reportModalTask.workId}
          workdir={normalizedWorkdir}
          taskTitle={reportModalTask.title}
          refetchKey={reportRefetchKey}
          onClose={() => setReportModalTask(null)}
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
            <p>Agent Activity Radar</p>
            <h3>누가 지금 무엇을 하는지</h3>
          </div>
          <span>{executionStatusCounts.total} agents</span>
        </header>
        <div className="agent-activity-rail-stats">
          <div>
            <span>실행 중</span>
            <strong>{executionStatusCounts.busy}</strong>
          </div>
          <div>
            <span>작업 중</span>
            <strong>{executionStatusCounts.active}</strong>
          </div>
          <div>
            <span>주의</span>
            <strong>{executionStatusCounts.warning}</strong>
          </div>
          <div>
            <span>대기</span>
            <strong>{executionStatusCounts.idle}</strong>
          </div>
        </div>

        <div className="agent-activity-rail-list">
          {agentExecutionSnapshots.length === 0 ? (
            <p className="agent-activity-empty">에이전트 데이터를 기다리는 중입니다.</p>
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
                      <span>{agent.orgLevel} · {agent.roleName}</span>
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
                    최신 업데이트 {snapshot.updatedAgo}
                  </p>
                  {snapshot.history.length > 0 ? (
                    <ul className="agent-activity-history">
                      {snapshot.history.slice(0, 3).map((event, index) => (
                        <li key={`${agent.id}-${event.timestamp}-${index}`}>
                          <span>{event.stage || event.source || "EVENT"}</span>
                          <p>{truncateMessage(event.message || "업데이트 없음", 68)}</p>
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

      <section className="team-capacity-panel section-card">
        <header className="team-capacity-header">
          <div>
            <p>Team Capacity</p>
            <h3>Chief Capacity Controller</h3>
          </div>
          <select
            value={selectedGroupId}
            onChange={(event) => setSelectedChiefGroupId(event.target.value)}
            disabled={!orgChartQuery.data?.groups.length}
          >
            {(orgChartQuery.data?.groups ?? []).map((group) => (
              <option key={group.groupId} value={group.groupId}>
                {group.groupName}
              </option>
            ))}
          </select>
        </header>

        <div className="team-capacity-status-grid">
          <article>
            <span>Queue</span>
            <strong>{currentScalingStatus?.queueDepth ?? 0}</strong>
          </article>
          <article>
            <span>In Progress</span>
            <strong>{currentScalingStatus?.inProgressWorkOrders ?? 0}</strong>
          </article>
          <article>
            <span>Risk High</span>
            <strong>{currentScalingStatus?.riskHighCount ?? 0}</strong>
          </article>
          <article>
            <span>Lead</span>
            <strong>
              {(currentScalingStatus?.lead.active ? "active" : "off") +
                ` / ${currentScalingStatus?.lead.required ? "required" : "optional"}`}
            </strong>
          </article>
          <article>
            <span>Members</span>
            <strong>
              {`${currentScalingStatus?.members.active ?? 0} active`}
            </strong>
          </article>
          <article>
            <span>Desired</span>
            <strong>
              {`${currentScalingStatus?.members.desired ?? 0} target`}
            </strong>
          </article>
        </div>

        <section className="stage-flow-panel">
          <header className="stage-flow-header">
            <div>
              <p>Cycle Stage</p>
              <h4>PLAN · WORK · REVIEW · COMPOUND</h4>
            </div>
            <span>
              {runtimeStageContext.activeWorkId
                ? `work: ${runtimeStageContext.activeWorkId}`
                : "work: 없음"}
            </span>
          </header>
          <div className="stage-flow-track" role="tablist" aria-label="cycle-stage-track">
            {EXECUTION_STAGES.map((stage) => {
              const progress = runtimeStageContext.stageProgress[stage];
              return (
                <button
                  key={stage}
                  type="button"
                  className={`stage-flow-chip stage-flow-chip-${progress} ${
                    focusedStage === stage ? "stage-flow-chip-focused" : ""
                  }`}
                  onClick={() => setFocusedStage(stage)}
                >
                  <strong>{stage}</strong>
                  <span>{STAGE_GUIDES[stage].label}</span>
                </button>
              );
            })}
          </div>
          <article className="stage-flow-brief">
            <header>
              <strong>{focusedStageGuide.label}</strong>
              <span>Owner: {focusedStageGuide.owner}</span>
            </header>
            <p>{focusedStageGuide.ceoAction}</p>
            {runtimeStageContext.stageSummary ? (
              <p className="stage-flow-summary">
                latest: {truncateMessage(runtimeStageContext.stageSummary, 96)}
              </p>
            ) : null}
            <ul>
              {focusedStageGuide.checklist.map((item) => (
                <li key={`${focusedStage}-${item}`}>{item}</li>
              ))}
            </ul>
            <div className="stage-flow-actions">
              <button
                type="button"
                className="button secondary"
                onClick={() => {
                  setDirectiveInstruction(focusedStageTemplate);
                  setDirectiveMessage(`${focusedStage} 단계 지시 템플릿을 입력했습니다.`);
                }}
              >
                단계 지시 템플릿 입력
              </button>
            </div>
          </article>
        </section>

        <section className="stage-inbox-panel">
          <header>
            <strong>Approval Inbox</strong>
            <span>{runtimeStageContext.inbox.length} items</span>
          </header>
          {runtimeStageContext.currentStage === "WORK" ? (
            <p className="team-capacity-meta">
              WORK 단계는 승인 게이트를 통과해도 실행이 끝나야 REVIEW로 전환됩니다.
            </p>
          ) : null}
          {runtimeStageContext.inbox.length === 0 ? (
            <p>현재 승인/리뷰 대기 항목이 없습니다.</p>
          ) : (
            <div className="stage-inbox-list">
              {runtimeStageContext.inbox.map((item) => {
                const templateStage = item.stage === "BLOCKED" ? "REVIEW" : item.stage;
                const transition = resolveInboxTransition(item);
                const canCreateApproval = !!transition;

                return (
                  <article key={item.id} className={`stage-inbox-item stage-inbox-${item.level}`}>
                    <header>
                      <strong>{item.stage}</strong>
                      <span>{formatRelativeTime(item.updatedAt, activityNowMs)}</span>
                    </header>
                    <p>{truncateMessage(item.title, 72)}</p>
                    <p>{item.reason}</p>
                    {transition ? (
                      <p className="stage-inbox-transition">
                        transition: {transition.transitionKey}
                        {item.requiresUserApproval ? " · user approval 필요" : ""}
                      </p>
                    ) : (
                      <p className="stage-inbox-transition">
                        승인 전환 키를 자동으로 판단하지 못했습니다.
                      </p>
                    )}
                    <div className="stage-inbox-actions">
                      <button
                        type="button"
                        className="button secondary"
                        onClick={() => {
                          setDirectiveInstruction(
                            buildStageDirectiveTemplate(templateStage, {
                              workId: item.workId,
                              title: item.title,
                              status: runtimeStageContext.activeStatus,
                            }),
                          );
                          setDirectiveMessage(
                            `${item.workId} 대응을 위한 ${templateStage} 지시 템플릿을 입력했습니다.`,
                          );
                        }}
                      >
                        대응 지시 템플릿
                      </button>
                      <button
                        type="button"
                        className="button"
                        onClick={() => createApprovalEventMutation.mutate(item)}
                        disabled={
                          !canCreateApproval ||
                          createApprovalEventMutation.isPending
                        }
                      >
                        {createApprovalEventMutation.isPending &&
                        activeApprovalItemId === item.id
                          ? "승인 이벤트 생성 중..."
                          : "승인 이벤트 생성"}
                      </button>
                    </div>
                  </article>
                );
              })}
            </div>
          )}
        </section>

        <section className="stage-inbox-panel">
          <header>
            <strong>업무 현황</strong>
            <span>{workTasks.length}건</span>
          </header>
          {workTasks.length === 0 ? (
            <div style={{ padding: "24px 16px", textAlign: "center", color: "#475569", fontSize: "12px" }}>
              <div style={{ fontSize: "24px", marginBottom: "8px", opacity: 0.4 }}>🏢</div>
              진행 중인 업무가 없습니다
            </div>
          ) : (
            <div className="stage-inbox-list">
              {workTasks.map((task) => {
                const isPaused = task.status === "paused";
                const isDone = ["done", "cycle_end"].includes(task.status);
                const normalizedTaskStatus = task.status.trim().toLowerCase();
                const isInProgress = [
                  "working", "work", "in-progress", "reviewing", "review",
                ].includes(normalizedTaskStatus);

                const statusMeta = isDone
                  ? { label: "완료", color: "#4ade80", bg: "rgba(74,222,128,0.1)", icon: "✅" }
                  : isPaused
                    ? { label: "일시정지", color: "#94a3b8", bg: "rgba(148,163,184,0.1)", icon: "⏸️" }
                    : normalizedTaskStatus === "plan" || normalizedTaskStatus === "planning"
                      ? { label: "기획 중", color: "#60a5fa", bg: "rgba(96,165,250,0.1)", icon: "🗺️" }
                      : normalizedTaskStatus === "work" || normalizedTaskStatus === "working"
                        ? { label: "실행 중", color: "#34d399", bg: "rgba(52,211,153,0.1)", icon: "⚡" }
                        : normalizedTaskStatus === "review" || normalizedTaskStatus === "reviewing"
                          ? { label: "검토 중", color: "#f59e0b", bg: "rgba(245,158,11,0.1)", icon: "🔍" }
                          : normalizedTaskStatus === "compound"
                            ? { label: "통합 중", color: "#a78bfa", bg: "rgba(167,139,250,0.1)", icon: "🔗" }
                            : { label: task.status.toUpperCase(), color: "#94a3b8", bg: "rgba(148,163,184,0.08)", icon: "📋" };

                return (
                  <article
                    key={task.workId}
                    style={{
                      padding: "14px",
                      borderRadius: "12px",
                      background: isDone ? "rgba(74,222,128,0.05)" : "rgba(15,23,42,0.5)",
                      border: `1px solid ${isDone ? "rgba(74,222,128,0.2)" : "rgba(255,255,255,0.06)"}`,
                      marginBottom: "8px",
                      transition: "border-color 0.2s ease",
                    }}
                  >
                    <div style={{ display: "flex", justifyContent: "space-between", alignItems: "flex-start", marginBottom: "8px" }}>
                      <span style={{
                        display: "inline-flex",
                        alignItems: "center",
                        gap: "5px",
                        fontSize: "10px",
                        fontWeight: "700",
                        padding: "3px 8px",
                        borderRadius: "6px",
                        background: statusMeta.bg,
                        color: statusMeta.color,
                        border: `1px solid ${statusMeta.color}33`,
                      }}>
                        {statusMeta.icon} {statusMeta.label}
                      </span>
                      <span style={{ fontSize: "10px", color: "#475569", fontFamily: "monospace" }}>
                        {task.assignee}
                      </span>
                    </div>
                    <div style={{ fontSize: "12px", fontWeight: "600", color: "#e2e8f0", lineHeight: 1.4, marginBottom: "10px" }}>
                      {task.title}
                    </div>
                    <div style={{ display: "flex", gap: "6px", flexWrap: "wrap" }}>
                      {isDone && (
                        <button
                          type="button"
                          style={{
                            padding: "6px 12px",
                            borderRadius: "7px",
                            background: "rgba(99,102,241,0.15)",
                            border: "1px solid rgba(99,102,241,0.35)",
                            color: "#a5b4fc",
                            fontSize: "11px",
                            fontWeight: "700",
                            cursor: "pointer",
                            display: "flex",
                            alignItems: "center",
                            gap: "4px",
                          }}
                          onClick={() => setReportModalTask({ workId: task.workId, title: task.title })}
                        >
                          📋 보고서 보기
                        </button>
                      )}
                      {!isDone && !isPaused ? (
                        <button
                          type="button"
                          className="button secondary"
                          disabled={pauseTaskMutation.isPending}
                          onClick={() => pauseTaskMutation.mutate(task.workId)}
                        >
                          일시정지
                        </button>
                      ) : null}
                      {isPaused ? (
                        <button
                          type="button"
                          className="button"
                          disabled={resumeTaskMutation.isPending}
                          onClick={() => resumeTaskMutation.mutate(task.workId)}
                        >
                          재개
                        </button>
                      ) : null}
                      <button
                        type="button"
                        className="button danger"
                        disabled={deleteTaskMutation.isPending || isInProgress}
                        onClick={() => {
                          if (!confirm(`정말 task를 삭제하시겠습니까?\n\n${task.workId}`)) {
                            return;
                          }
                          deleteTaskMutation.mutate(task.workId);
                        }}
                        title={isInProgress ? "실행 중 task는 일시정지 후 삭제할 수 있습니다." : undefined}
                      >
                        삭제
                      </button>
                    </div>
                  </article>
                );
              })}
            </div>
          )}
        </section>

        <section className="runtime-execution-panel">
          <header>
            <strong>Execution & Permission Settings</strong>
            <span>Codex · Claude · Gemini</span>
          </header>
          <label>
            CLI timeout (ms)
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
          <label className="runtime-execution-toggle">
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
            <span>Directive 자동 승인 사용 (`false`면 Approval Inbox에서 수동 승인)</span>
          </label>
          <label>
            codex extra args
            <input
              type="text"
              value={executionSettingsDraft.codexExtraArgs}
              onChange={(event) =>
                setExecutionSettingsDraft((previous) => ({
                  ...previous,
                  codexExtraArgs: event.target.value,
                }))
              }
              placeholder="예: --sandbox workspace-write --ask-for-approval on-failure"
            />
          </label>
          <label>
            claude extra args
            <input
              type="text"
              value={executionSettingsDraft.claudeExtraArgs}
              onChange={(event) =>
                setExecutionSettingsDraft((previous) => ({
                  ...previous,
                  claudeExtraArgs: event.target.value,
                }))
              }
              placeholder="예: --permission-mode workspace-write"
            />
          </label>
          <label>
            gemini extra args
            <input
              type="text"
              value={executionSettingsDraft.geminiExtraArgs}
              onChange={(event) =>
                setExecutionSettingsDraft((previous) => ({
                  ...previous,
                  geminiExtraArgs: event.target.value,
                }))
              }
              placeholder="예: --sandbox workspace-write"
            />
          </label>
          <div className="runtime-execution-actions">
            <button
              type="button"
              className="button secondary"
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
              className="button"
              onClick={() => saveExecutionSettingsMutation.mutate(executionSettingsDraft)}
              disabled={saveExecutionSettingsMutation.isPending}
            >
              {saveExecutionSettingsMutation.isPending
                ? "실행 설정 저장 중..."
                : "실행 설정 저장"}
            </button>
          </div>
        </section>

        <section className="runtime-execution-panel">
          <header>
            <strong>User Approval Actor</strong>
            <span>최종 승인 이벤트용</span>
          </header>
          <label>
            user id
            <input
              type="text"
              value={approvalActor}
              onChange={(event) => setApprovalActor(event.target.value)}
              placeholder="ceo-user"
            />
          </label>
          <label>
            user token
            <input
              type="password"
              value={approvalToken}
              onChange={(event) => setApprovalToken(event.target.value)}
              placeholder="AGENT_COMPANY_USER_APPROVAL_TOKEN"
            />
          </label>
          <p className="team-capacity-meta">
            서버 토큰이 설정된 경우에만 값이 검증됩니다. 미설정이면 user id만으로 진행됩니다.
          </p>
        </section>

        {compoundFollowUpSuggestion ? (
          <section className="stage-inbox-panel">
            <header>
              <strong>COMPOUND Follow-up</strong>
              <span>CEO Directive 추천</span>
            </header>
            <p className="team-capacity-meta">{compoundFollowUpSuggestion.summary}</p>
            <div className="stage-inbox-actions">
              <button
                type="button"
                className="button secondary"
                onClick={() => {
                  setDirectiveInstruction(compoundFollowUpSuggestion.directiveDraft);
                  setDirectiveMessage(
                    "COMPOUND 후속 제안을 CEO Directive 입력창에 반영했습니다.",
                  );
                }}
              >
                CEO Directive에 반영
              </button>
            </div>
          </section>
        ) : null}
        {runtimeStageContext.currentStage === "COMPOUND" &&
        compoundFollowUpQuery.isFetching &&
        !compoundFollowUpSuggestion ? (
          <p className="team-capacity-meta">COMPOUND 후속 제안을 확인 중입니다...</p>
        ) : null}

        <form
          className="team-capacity-directive-form"
          onSubmit={(event) => {
            event.preventDefault();
            const trimmed = directiveInstruction.trim();
            if (!trimmed || !normalizedWorkdir) {
              return;
            }
            if (!hasChiefTarget) {
              setDirectiveMessage(
                "Directive 실행 전 chief 에이전트를 최소 1명 생성해 주세요.",
              );
              return;
            }
            submitDirectiveMutation.mutate(trimmed);
          }}
        >
          <label htmlFor="ceo-directive-input">CEO Directive</label>
          <textarea
            id="ceo-directive-input"
            value={directiveInstruction}
            onChange={(event) => setDirectiveInstruction(event.target.value)}
            placeholder="예: 결제 이탈률 20% 개선을 위한 실행 사이클을 시작해줘"
            rows={3}
          />
          <div className="team-capacity-inline">
            <select
              value={directivePriority}
              onChange={(event) =>
                setDirectivePriority(event.target.value as "low" | "medium" | "high")
              }
            >
              <option value="low">priority: low</option>
              <option value="medium">priority: medium</option>
              <option value="high">priority: high</option>
            </select>
            <select
              value={directiveRiskLevel}
              onChange={(event) =>
                setDirectiveRiskLevel(event.target.value as RuntimeRiskLevel)
              }
            >
              <option value="low">risk: low</option>
              <option value="unknown">risk: unknown</option>
              <option value="high">risk: high</option>
            </select>
            <button
              type="submit"
              className="button"
              disabled={
                submitDirectiveMutation.isPending ||
                !normalizedWorkdir ||
                !hasChiefTarget
              }
            >
              {submitDirectiveMutation.isPending ? "Directive 실행 중..." : "CEO Directive 실행"}
            </button>
          </div>
        </form>

        <div className="team-capacity-policy-grid">
          <label>
            minMembers
            <input
              type="number"
              min={1}
              value={scalingPolicyDraft.minMembers}
              onChange={(event) =>
                setScalingPolicyDraft((previous) => ({
                  ...previous,
                  minMembers: Math.max(1, Number(event.target.value) || 1),
                }))
              }
            />
          </label>
          <label>
            maxMembers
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
          <label>
            throughput/member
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
          <label>
            evalSec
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
          <label>
            cooldownSec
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

        <div className="team-capacity-actions">
          <button
            type="button"
            className="button secondary"
            onClick={() => saveScalingPolicyMutation.mutate(scalingPolicyDraft)}
            disabled={!normalizedWorkdir || saveScalingPolicyMutation.isPending}
          >
            {saveScalingPolicyMutation.isPending ? "정책 저장 중..." : "정책 저장"}
          </button>
          <button
            type="button"
            className="button"
            onClick={() => reconcileScalingMutation.mutate("dashboard-manual")}
            disabled={!normalizedWorkdir || !selectedGroupId || reconcileScalingMutation.isPending}
          >
            {reconcileScalingMutation.isPending ? "Reconcile 중..." : "Reconcile 실행"}
          </button>
        </div>

        {selectedGroup ? (
          <p className="team-capacity-meta">
            selected chief group: {selectedGroup.groupName}
          </p>
        ) : null}
        {directiveMessage ? (
          <p className="team-capacity-message">{directiveMessage}</p>
        ) : null}
        {activeExecutionMessage ? (
          <p className="team-capacity-meta">{activeExecutionMessage}</p>
        ) : null}

        {normalizedWorkdir ? (
          <button
            onClick={() => setIsLogTerminalOpen(true)}
            style={{
              marginTop: 6,
              padding: "5px 12px",
              background: "rgba(99,102,241,0.12)",
              border: "1px solid rgba(99,102,241,0.35)",
              borderRadius: 6,
              color: "#a5b4fc",
              fontSize: 12,
              cursor: "pointer",
              fontFamily: "monospace",
              letterSpacing: "0.02em",
            }}
          >
            ❯_ 터미널 열기
          </button>
        ) : null}

        {!hasChiefTarget ? (
          <p className="team-capacity-message">
            현재 chief가 없어 Directive가 실행되지 않습니다.
          </p>
        ) : null}

        <div className="team-capacity-feed">
          {scalingFeed.length === 0 ? (
            <p>스케일링 이벤트를 기다리는 중입니다.</p>
          ) : (
            scalingFeed.map((item) => (
              <article key={item.id}>
                <header>
                  <strong>{item.eventType}</strong>
                  <span>{formatRelativeTime(item.timestamp, activityNowMs)}</span>
                </header>
                <p>{`group=${item.chiefGroupId} / state=${item.state}`}</p>
                <p>{item.reason}</p>
                {item.decisions.length > 0 ? (
                  <p>{item.decisions.join(", ")}</p>
                ) : null}
              </article>
            ))
          )}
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
          }}
        >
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
              <AgentCreateForm onSuccess={() => setAddPanelOpen(false)} />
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
                <OrganizationPage />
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
