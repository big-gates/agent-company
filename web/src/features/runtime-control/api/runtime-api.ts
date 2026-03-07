import type {
  AgentHeatmap,
  CycleCompletion,
  CycleReport,
  DirectiveHistory,
  ExperienceStats,
  ExperienceTimeline,
  LearningExtractResponse,
  LearningPredictResponse,
  LearningStatsResponse,
  LearningTrainResponse,
  NextDirectiveSuggestion,
  QualityPredictResponse,
  EvoInitResponse,
  EvoSelectResponse,
  EvoEvolveResponse,
  EvoStatusResponse,
  MetaAnalyzeResponse,
  MetaStatusResponse,
  MetaApproveResponse,
  MetaABResponse,
  RuntimeApprovalValidateRequest,
  RuntimeApprovalValidateResult,
  RuntimeAgentMessageRequest,
  RuntimeAgentMessageResponse,
  RuntimeAgentGuidelinesResponse,
  RuntimeDirectiveDraftRequest,
  RuntimeDirectiveDraftResponse,
  RuntimeDirectiveRequest,
  RuntimeDirectiveResponse,
  RuntimeMemberScorePolicyApproveRequest,
  RuntimeMemberScorePolicyApproveResponse,
  RuntimeMemberScorePolicyApplyRequest,
  RuntimeMemberScorePolicyApplyResponse,
  RuntimeMemberScorePolicyPreviewRequest,
  RuntimeMemberScorePolicyPreviewResponse,
  RuntimeMemberScorePolicyRollbackRequest,
  RuntimeMemberScorePolicyRollbackResponse,
  RuntimeScalingPolicy,
  RuntimeScalingPolicyResponse,
  RuntimeScalingPolicySaveResponse,
  RuntimeScalingReconcileRequest,
  RuntimeScalingReconcileResponse,
  RuntimeScalingStatus,
  RuntimeUserApprovalAuth,
  RuntimeUserApprovalRequest,
  RuntimeUserApprovalResponse,
  RuntimeOperatingModeRequest,
  RuntimeOperatingModeResponse,
  RuntimeMetricsResponse,
  RuntimeOrgChartResponse,
  RuntimeProvidersResponse,
  RuntimeExecutionSettings,
  RuntimeSettings,
  RuntimeSnapshot,
  RuntimeWorktreeDeleteResponse,
  RuntimeWorktreesResponse,
} from "@/features/runtime-control/model/runtime-types";

const DEFAULT_BASE_URL = "http://127.0.0.1:4070";

function resolveBaseUrl(value: string | undefined, fallback: string) {
  if (!value) {
    return fallback;
  }

  const normalized = value.trim();
  if (!normalized) {
    return fallback;
  }

  return normalized.replace(/\/+$/, "");
}

function normalizeMessage(value: string) {
  return value.replace(/\s+/g, " ").trim();
}

function previewMessage(value: string, maxLength = 180) {
  const normalized = normalizeMessage(value);
  if (!normalized) {
    return "";
  }

  if (normalized.length <= maxLength) {
    return normalized;
  }

  return `${normalized.slice(0, maxLength - 1)}…`;
}

function extractRuntimeErrorMessage(payload: unknown) {
  if (typeof payload === "string") {
    return previewMessage(payload);
  }

  if (!payload || typeof payload !== "object") {
    return "";
  }

  const candidates = [
    "error",
    "message",
    "detail",
    "errorMessage",
  ] as const;

  for (const key of candidates) {
    const value = (payload as Record<string, unknown>)[key];
    if (typeof value === "string" && value.trim()) {
      return previewMessage(value);
    }
  }

  return "";
}

const RUNTIME_API_BASE_URL = resolveBaseUrl(
  import.meta.env.VITE_RUNTIME_API_BASE_URL,
  DEFAULT_BASE_URL,
);
const RUNTIME_WS_URL_FROM_ENV = resolveBaseUrl(
  import.meta.env.VITE_RUNTIME_WS_URL,
  "",
);

async function requestRuntime<T>(
  path: string,
  init?: RequestInit,
): Promise<T> {
  const endpoint = `${RUNTIME_API_BASE_URL}${path}`;
  let response: Response;
  const headers = new Headers(init?.headers);
  if (!headers.has("Content-Type")) {
    headers.set("Content-Type", "application/json");
  }
  const { headers: _ignored, ...restInit } = init ?? {};

  try {
    response = await fetch(endpoint, {
      ...restInit,
      headers,
    });
  } catch (error) {
    const reason =
      error instanceof Error && error.message.trim()
        ? previewMessage(error.message)
        : "알 수 없는 네트워크 오류";
    throw new Error(`API 서버 연결 실패 (${path}, base=${RUNTIME_API_BASE_URL}): ${reason}`);
  }

  let payload: unknown = null;
  const rawText = await response.text().catch(() => "");
  if (rawText.trim()) {
    try {
      payload = JSON.parse(rawText) as unknown;
    } catch {
      payload = rawText;
    }
  }

  if (!response.ok) {
    const message =
      extractRuntimeErrorMessage(payload) ||
      `${response.status} ${response.statusText || "HTTP_ERROR"}`;
    throw new Error(
      `런타임 API 호출 실패 (${response.status}, ${path}, base=${RUNTIME_API_BASE_URL}): ${message}`,
    );
  }

  return payload as T;
}

export async function getRuntimeStatus(workdir: string) {
  const encoded = encodeURIComponent(workdir);
  return await requestRuntime<RuntimeSnapshot>(`/api/runtime/status?workdir=${encoded}`);
}

export type ResetMode = "none" | "soft" | "hard";

export async function initRuntime(
  workdir: string,
  options?: { resetMode?: ResetMode },
) {
  return await requestRuntime<RuntimeSnapshot>("/api/runtime/init", {
    method: "POST",
    body: JSON.stringify({
      workdir,
      resetMode: options?.resetMode ?? "none",
    }),
  });
}

export async function startRuntime(workdir: string) {
  return await requestRuntime<RuntimeSnapshot>("/api/runtime/start", {
    method: "POST",
    body: JSON.stringify({ workdir }),
  });
}

export async function stopRuntime(workdir?: string) {
  return await requestRuntime<RuntimeSnapshot>("/api/runtime/stop", {
    method: "POST",
    body: JSON.stringify({ workdir }),
  });
}

export async function getRuntimeProviders() {
  return await requestRuntime<RuntimeProvidersResponse>("/api/runtime/providers");
}

export async function getRuntimeOperatingMode(workdir: string) {
  const encoded = encodeURIComponent(workdir);
  return await requestRuntime<RuntimeOperatingModeResponse>(
    `/api/runtime/mode?workdir=${encoded}`,
  );
}

export async function saveRuntimeOperatingMode(
  request: RuntimeOperatingModeRequest,
) {
  return await requestRuntime<RuntimeOperatingModeResponse>("/api/runtime/mode", {
    method: "POST",
    body: JSON.stringify(request),
  });
}

export async function getRuntimeAgentGuidelines(workdir: string) {
  const encoded = encodeURIComponent(workdir);
  return await requestRuntime<RuntimeAgentGuidelinesResponse>(
    `/api/runtime/agent-guidelines?workdir=${encoded}`,
  );
}

export async function getRuntimeOrgChart(workdir: string) {
  const encoded = encodeURIComponent(workdir);
  return await requestRuntime<RuntimeOrgChartResponse>(
    `/api/runtime/org-chart?workdir=${encoded}`,
  );
}

export async function validateRuntimeApproval(
  request: RuntimeApprovalValidateRequest,
) {
  return await requestRuntime<RuntimeApprovalValidateResult>(
    "/api/runtime/approval/validate",
    {
      method: "POST",
      body: JSON.stringify(request),
    },
  );
}

export async function recordRuntimeUserApproval(
  request: RuntimeUserApprovalRequest,
  auth: RuntimeUserApprovalAuth,
) {
  return await requestRuntime<RuntimeUserApprovalResponse>(
    "/api/runtime/approval/user",
    {
      method: "POST",
      headers: {
        "x-agent-company-user-id": auth.userId,
        "x-agent-company-user-role": "ceo",
        "x-agent-company-user-token": auth.token,
      },
      body: JSON.stringify(request),
    },
  );
}

export async function sendRuntimeAgentMessage(
  request: RuntimeAgentMessageRequest,
) {
  return await requestRuntime<RuntimeAgentMessageResponse>("/api/runtime/messages", {
    method: "POST",
    body: JSON.stringify(request),
  });
}

export async function getRuntimeMetrics(workdir: string, options?: { limit?: number }) {
  const encoded = encodeURIComponent(workdir);
  const limit = Math.max(1, Math.min(options?.limit ?? 200, 2000));
  return await requestRuntime<RuntimeMetricsResponse>(
    `/api/runtime/metrics?workdir=${encoded}&limit=${limit}`,
  );
}

export async function applyRuntimeMemberScorePolicy(
  request: RuntimeMemberScorePolicyApplyRequest,
) {
  return await requestRuntime<RuntimeMemberScorePolicyApplyResponse>(
    "/api/runtime/worker-score-policy/apply",
    {
      method: "POST",
      body: JSON.stringify(request),
    },
  );
}

export async function previewRuntimeMemberScorePolicy(
  request: RuntimeMemberScorePolicyPreviewRequest,
) {
  return await requestRuntime<RuntimeMemberScorePolicyPreviewResponse>(
    "/api/runtime/worker-score-policy/preview",
    {
      method: "POST",
      body: JSON.stringify(request),
    },
  );
}

export async function approveRuntimeMemberScorePolicy(
  request: RuntimeMemberScorePolicyApproveRequest,
) {
  return await requestRuntime<RuntimeMemberScorePolicyApproveResponse>(
    "/api/runtime/worker-score-policy/approve",
    {
      method: "POST",
      body: JSON.stringify(request),
    },
  );
}

export async function rollbackRuntimeMemberScorePolicy(
  request: RuntimeMemberScorePolicyRollbackRequest,
) {
  return await requestRuntime<RuntimeMemberScorePolicyRollbackResponse>(
    "/api/runtime/worker-score-policy/rollback",
    {
      method: "POST",
      body: JSON.stringify(request),
    },
  );
}

export async function submitRuntimeDirective(
  request: RuntimeDirectiveRequest,
  auth?: { userId?: string },
) {
  return await requestRuntime<RuntimeDirectiveResponse>("/api/runtime/directives", {
    method: "POST",
    headers: {
      "x-agent-company-user-id": auth?.userId?.trim() || "ceo-user",
      "x-agent-company-user-role": "ceo",
    },
    body: JSON.stringify(request),
  });
}

export async function draftRuntimeDirective(
  request: RuntimeDirectiveDraftRequest,
  auth?: { userId?: string },
) {
  return await requestRuntime<RuntimeDirectiveDraftResponse>("/api/runtime/directives/draft", {
    method: "POST",
    headers: {
      "x-agent-company-user-id": auth?.userId?.trim() || "ceo-user",
      "x-agent-company-user-role": "ceo",
    },
    body: JSON.stringify(request),
  });
}

export async function getRuntimeScalingPolicy(workdir: string) {
  const encoded = encodeURIComponent(workdir);
  return await requestRuntime<RuntimeScalingPolicyResponse>(
    `/api/runtime/scaling/policy?workdir=${encoded}`,
  );
}

export async function saveRuntimeScalingPolicy(
  request: { workdir: string } & RuntimeScalingPolicy,
) {
  return await requestRuntime<RuntimeScalingPolicySaveResponse>(
    "/api/runtime/scaling/policy",
    {
      method: "POST",
      body: JSON.stringify(request),
    },
  );
}

export async function getRuntimeScalingStatus(
  workdir: string,
  chiefGroupId?: string | null,
) {
  const encodedWorkdir = encodeURIComponent(workdir);
  const encodedGroup = chiefGroupId ? `&chiefGroupId=${encodeURIComponent(chiefGroupId)}` : "";
  return await requestRuntime<RuntimeScalingStatus>(
    `/api/runtime/scaling/status?workdir=${encodedWorkdir}${encodedGroup}`,
  );
}

export async function reconcileRuntimeScaling(
  request: RuntimeScalingReconcileRequest,
) {
  return await requestRuntime<RuntimeScalingReconcileResponse>(
    "/api/runtime/scaling/reconcile",
    {
      method: "POST",
      body: JSON.stringify(request),
    },
  );
}

export async function getRuntimeSettings() {
  return await requestRuntime<RuntimeSettings>("/api/runtime/settings");
}

export async function saveRuntimeSettings(settings: {
  workdir: string | null;
  workdirs: string[];
  execution?: Partial<RuntimeExecutionSettings>;
}) {
  return await requestRuntime<RuntimeSettings>("/api/runtime/settings", {
    method: "POST",
    body: JSON.stringify(settings),
  });
}

export async function getRuntimeWorktrees(workdir: string) {
  const encoded = encodeURIComponent(workdir);
  return await requestRuntime<RuntimeWorktreesResponse>(
    `/api/runtime/worktrees?workdir=${encoded}`,
  );
}

export async function deleteRuntimeWorktree(request: {
  workdir: string;
  key?: string;
  all?: boolean;
}) {
  return await requestRuntime<RuntimeWorktreeDeleteResponse>("/api/runtime/worktrees", {
    method: "POST",
    body: JSON.stringify(request),
  });
}

export async function sendRuntimeCommand(
  workdir: string,
  agentId: string,
  provider: "claude" | "gemini" | "codex",
  command: string,
) {
  return await requestRuntime<{ ok: boolean; requestId: string }>("/api/runtime/command", {
    method: "POST",
    body: JSON.stringify({ workdir, agent: agentId, provider, command }),
  });
}

export async function cancelRuntimeCommand(
  workdir: string,
  agentId: string,
  requestId: string,
) {
  return await requestRuntime<{ ok: boolean; requestId: string }>(
    "/api/runtime/command/cancel",
    {
      method: "POST",
      body: JSON.stringify({ workdir, agent: agentId, requestId }),
    },
  );
}

export async function pauseTask(workdir: string, workId: string) {
  return await requestRuntime<import("@/features/runtime-control/model/runtime-types").RuntimeSnapshot>(
    "/api/runtime/tasks/pause",
    {
      method: "POST",
      body: JSON.stringify({ workdir, workId }),
    },
  );
}

export async function resumeTask(workdir: string, workId: string) {
  return await requestRuntime<import("@/features/runtime-control/model/runtime-types").RuntimeSnapshot>(
    "/api/runtime/tasks/resume",
    {
      method: "POST",
      body: JSON.stringify({ workdir, workId }),
    },
  );
}

// Phase 57: Runtime loop pause/resume
export type PauseResumeRequest = { workdir: string };

export async function pauseRuntime(workdir: string): Promise<{ ok: boolean; status: string }> {
  return await requestRuntime<{ ok: boolean; status: string }>("/api/runtime/pause", {
    method: "POST",
    body: JSON.stringify({ workdir }),
  });
}

export async function resumeRuntime(workdir: string): Promise<{ ok: boolean; status: string }> {
  return await requestRuntime<{ ok: boolean; status: string }>("/api/runtime/resume", {
    method: "POST",
    body: JSON.stringify({ workdir }),
  });
}

export async function retryTask(workdir: string, workId: string) {
  return await requestRuntime<import("@/features/runtime-control/model/runtime-types").RuntimeSnapshot>(
    "/api/runtime/tasks/retry",
    {
      method: "POST",
      body: JSON.stringify({ workdir, workId }),
    },
  );
}

export async function deleteTask(workdir: string, workId: string) {
  return await requestRuntime<import("@/features/runtime-control/model/runtime-types").RuntimeSnapshot>(
    "/api/runtime/tasks/delete",
    {
      method: "POST",
      body: JSON.stringify({ workdir, workId }),
    },
  );
}

export async function getLatestLogs(workdir: string): Promise<string> {
  const encoded = encodeURIComponent(workdir);
  return await requestRuntime<string>(`/api/runtime/logs?workdir=${encoded}`);
}

export async function getCycleReport(workdir: string, workId: string): Promise<CycleReport> {
  const encoded = encodeURIComponent(workdir);
  const encodedWorkId = encodeURIComponent(workId);
  return await requestRuntime<CycleReport>(
    `/api/runtime/cycle-report?workdir=${encoded}&workId=${encodedWorkId}`,
  );
}

/** Phase 57: 사이클 보고서 마크다운 파일 다운로드 URL을 반환한다. */
export function getCycleReportExportUrl(workdir: string, workId: string): string {
  const encoded = encodeURIComponent(workdir);
  const encodedWorkId = encodeURIComponent(workId);
  return `/api/runtime/cycle-report/export?workdir=${encoded}&workId=${encodedWorkId}`;
}

export async function getExperienceStats(workdir: string): Promise<ExperienceStats> {
  const encoded = encodeURIComponent(workdir);
  return await requestRuntime<ExperienceStats>(`/api/runtime/experience-stats?workdir=${encoded}`);
}

export async function getExperienceTimeline(
  workdir: string,
  days = 30,
): Promise<ExperienceTimeline> {
  const encoded = encodeURIComponent(workdir);
  return await requestRuntime<ExperienceTimeline>(
    `/api/runtime/experience-timeline?workdir=${encoded}&days=${days}`,
  );
}

export async function getNextDirectiveSuggestion(
  workdir: string,
): Promise<NextDirectiveSuggestion> {
  const encoded = encodeURIComponent(workdir);
  return await requestRuntime<NextDirectiveSuggestion>(
    `/api/runtime/next-directive-suggestion?workdir=${encoded}`,
  );
}

// Learning Engine
export async function triggerLearningExtract(
  workdir: string,
): Promise<LearningExtractResponse> {
  return await requestRuntime<LearningExtractResponse>(
    `/api/runtime/learning/extract`,
    { method: "POST", body: JSON.stringify({ workdir }) },
  );
}

export async function getLearningStats(
  workdir: string,
): Promise<LearningStatsResponse> {
  const encoded = encodeURIComponent(workdir);
  return await requestRuntime<LearningStatsResponse>(
    `/api/runtime/learning/stats?workdir=${encoded}`,
  );
}

export async function triggerLearningTrain(
  workdir: string,
  timesteps = 10000,
): Promise<LearningTrainResponse> {
  return await requestRuntime<LearningTrainResponse>(
    `/api/runtime/learning/train`,
    { method: "POST", body: JSON.stringify({ workdir, timesteps }) },
  );
}

export async function getLearningPredict(
  workdir: string,
  state?: Record<string, unknown>,
): Promise<LearningPredictResponse> {
  return await requestRuntime<LearningPredictResponse>(
    `/api/runtime/learning/predict`,
    { method: "POST", body: JSON.stringify({ workdir, state }) },
  );
}

export async function predictQuality(
  workdir: string,
  state?: Record<string, unknown>,
): Promise<QualityPredictResponse> {
  return await requestRuntime<QualityPredictResponse>(
    `/api/runtime/learning/predict-quality`,
    { method: "POST", body: JSON.stringify({ workdir, state }) },
  );
}

// Layer 4: Prompt Evolution
export async function evoInit(
  workdir: string,
  popSize?: number,
): Promise<EvoInitResponse> {
  return await requestRuntime<EvoInitResponse>(`/api/runtime/evo/init`, {
    method: "POST",
    body: JSON.stringify({ workdir, popSize }),
  });
}

export async function evoSelect(
  workdir: string,
  workId: string,
  epsilon?: number,
): Promise<EvoSelectResponse> {
  return await requestRuntime<EvoSelectResponse>(`/api/runtime/evo/select`, {
    method: "POST",
    body: JSON.stringify({ workdir, workId, epsilon }),
  });
}

export async function evoEvolve(workdir: string): Promise<EvoEvolveResponse> {
  return await requestRuntime<EvoEvolveResponse>(`/api/runtime/evo/evolve`, {
    method: "POST",
    body: JSON.stringify({ workdir }),
  });
}

export async function evoStatus(workdir: string): Promise<EvoStatusResponse> {
  const encoded = encodeURIComponent(workdir);
  return await requestRuntime<EvoStatusResponse>(
    `/api/runtime/evo/status?workdir=${encoded}`,
  );
}

// Layer 5: Meta-Learning
export async function metaAnalyze(workdir: string): Promise<MetaAnalyzeResponse> {
  return await requestRuntime<MetaAnalyzeResponse>(`/api/runtime/meta/analyze`, {
    method: "POST",
    body: JSON.stringify({ workdir }),
  });
}

export async function metaStatus(workdir: string): Promise<MetaStatusResponse> {
  const encoded = encodeURIComponent(workdir);
  return await requestRuntime<MetaStatusResponse>(
    `/api/runtime/meta/status?workdir=${encoded}`,
  );
}

export async function metaApprove(
  workdir: string,
  directiveId: string,
): Promise<MetaApproveResponse> {
  return await requestRuntime<MetaApproveResponse>(`/api/runtime/meta/approve`, {
    method: "POST",
    body: JSON.stringify({ workdir, directiveId }),
  });
}

export async function metaReject(
  workdir: string,
  directiveId: string,
): Promise<MetaApproveResponse> {
  return await requestRuntime<MetaApproveResponse>(`/api/runtime/meta/reject`, {
    method: "POST",
    body: JSON.stringify({ workdir, directiveId }),
  });
}

export async function metaABCreate(
  workdir: string,
  directiveId: string,
): Promise<MetaABResponse> {
  return await requestRuntime<MetaABResponse>(`/api/runtime/meta/ab-create`, {
    method: "POST",
    body: JSON.stringify({ workdir, directiveId }),
  });
}

export async function metaABEval(
  workdir: string,
  testId: string,
): Promise<MetaABResponse> {
  return await requestRuntime<MetaABResponse>(`/api/runtime/meta/ab-eval`, {
    method: "POST",
    body: JSON.stringify({ workdir, testId }),
  });
}

// Phase 33: Agent Heatmap
export async function getAgentHeatmap(workdir: string): Promise<AgentHeatmap> {
  const encoded = encodeURIComponent(workdir);
  return await requestRuntime<AgentHeatmap>(`/api/runtime/agent-heatmap?workdir=${encoded}`);
}

// Phase 42: 사이클 완료율
export async function getCycleCompletion(workdir: string): Promise<CycleCompletion> {
  const encoded = encodeURIComponent(workdir);
  return await requestRuntime<CycleCompletion>(`/api/runtime/cycle-completion?workdir=${encoded}`);
}

// Phase 49: CEO 지시 이력
export async function getDirectiveHistory(workdir: string): Promise<DirectiveHistory> {
  const encoded = encodeURIComponent(workdir);
  return await requestRuntime<DirectiveHistory>(`/api/runtime/directives/history?workdir=${encoded}`);
}

// --- Team Templates ---

export async function getTeamTemplates() {
  return await requestRuntime<import("@/features/runtime-control/model/runtime-types").TeamTemplateListResponse>(
    "/api/runtime/team-templates",
  );
}

export async function getTeamRecommendations(workdir: string) {
  const encoded = encodeURIComponent(workdir);
  return await requestRuntime<import("@/features/runtime-control/model/runtime-types").TeamRecommendationResponse>(
    `/api/runtime/team-templates/recommend?workdir=${encoded}`,
  );
}

export async function generateTeam(instruction: string) {
  return await requestRuntime<import("@/features/runtime-control/model/runtime-types").GenerateTeamResponse>(
    "/api/runtime/team-templates/generate",
    {
      method: "POST",
      body: JSON.stringify({ instruction }),
    },
  );
}

export async function deployTeamTemplate(
  workdir: string,
  templateId: string,
  replaceExisting = true,
) {
  return await requestRuntime<import("@/features/runtime-control/model/runtime-types").TeamTemplateDeployResponse>(
    "/api/runtime/team-templates/deploy",
    {
      method: "POST",
      body: JSON.stringify({ workdir, templateId, replaceExisting }),
    },
  );
}

// --- Auto-compose ---

export async function autoComposeTeamPreview(workdir: string) {
  return await requestRuntime<import("@/features/runtime-control/model/runtime-types").AutoComposePreviewResponse>(
    "/api/runtime/team-templates/auto-compose",
    {
      method: "POST",
      body: JSON.stringify({ workdir, previewOnly: true }),
    },
  );
}

export async function autoComposeTeamDeploy(workdir: string, replaceExisting = true) {
  return await requestRuntime<import("@/features/runtime-control/model/runtime-types").AutoComposeDeployResponse>(
    "/api/runtime/team-templates/auto-compose",
    {
      method: "POST",
      body: JSON.stringify({ workdir, replaceExisting, previewOnly: false }),
    },
  );
}

// --- Team Export/Import ---

export async function exportAgents(workdir: string) {
  const encoded = encodeURIComponent(workdir);
  return await requestRuntime<unknown[]>(`/api/runtime/agents/export?workdir=${encoded}`);
}

export async function importAgents(
  workdir: string,
  agents: unknown[],
  replaceExisting = true,
) {
  return await requestRuntime<import("@/features/runtime-control/model/runtime-types").TeamTemplateDeployResponse>(
    "/api/runtime/agents/import",
    {
      method: "POST",
      body: JSON.stringify({ workdir, agents, replaceExisting }),
    },
  );
}

// Agent data migration (chief→orchestrator, lead/member→worker)
export interface MigrateAgentsResponse {
  ok: boolean;
  migratedCount: number;
  totalAgents: number;
  details: Array<{
    agentId: string;
    displayName: string;
    oldOrgLevel: string;
    newOrgLevel: string;
  }>;
}

export async function migrateAgents(workdir: string): Promise<MigrateAgentsResponse> {
  return await requestRuntime<MigrateAgentsResponse>("/api/runtime/migrate-agents", {
    method: "POST",
    body: JSON.stringify({ workdir }),
  });
}

export function getRuntimeWebSocketUrl() {
  if (RUNTIME_WS_URL_FROM_ENV.trim()) {
    return RUNTIME_WS_URL_FROM_ENV;
  }

  const base = new URL(RUNTIME_API_BASE_URL);
  const protocol = base.protocol === "https:" ? "wss:" : "ws:";
  return `${protocol}//${base.host}/ws/runtime`;
}
