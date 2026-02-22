import type {
  RuntimeApprovalValidateRequest,
  RuntimeApprovalValidateResult,
  RuntimeAgentMessageRequest,
  RuntimeAgentMessageResponse,
  RuntimeAgentGuidelinesResponse,
  RuntimeDirectiveRequest,
  RuntimeDirectiveResponse,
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
  RuntimeSettings,
  RuntimeSnapshot,
} from "@/features/runtime-control/model/runtime-types";

const DEFAULT_BASE_URL = "http://127.0.0.1:4070";
const RUNTIME_API_BASE_URL =
  import.meta.env.VITE_RUNTIME_API_BASE_URL ?? DEFAULT_BASE_URL;
const RUNTIME_WS_URL_FROM_ENV = import.meta.env.VITE_RUNTIME_WS_URL;

async function requestRuntime<T>(
  path: string,
  init?: RequestInit,
): Promise<T> {
  const response = await fetch(`${RUNTIME_API_BASE_URL}${path}`, {
    headers: {
      "Content-Type": "application/json",
      ...init?.headers,
    },
    ...init,
  });

  const payload = (await response.json().catch(() => null)) as
    | T
    | { error?: string; message?: string }
    | null;

  if (!response.ok) {
    const message =
      typeof payload === "object" &&
      payload !== null &&
      (("error" in payload && payload.error) ||
        ("message" in payload && payload.message))
        ? ("error" in payload ? payload.error : payload.message)
        : "런타임 API 호출에 실패했습니다.";

    throw new Error(message);
  }

  return payload as T;
}

export async function getRuntimeStatus(workdir: string) {
  const encoded = encodeURIComponent(workdir);
  return await requestRuntime<RuntimeSnapshot>(`/api/runtime/status?workdir=${encoded}`);
}

export async function initRuntime(
  workdir: string,
  options?: { reset?: boolean },
) {
  return await requestRuntime<RuntimeSnapshot>("/api/runtime/init", {
    method: "POST",
    body: JSON.stringify({
      workdir,
      reset: options?.reset ?? false,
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
}) {
  return await requestRuntime<RuntimeSettings>("/api/runtime/settings", {
    method: "POST",
    body: JSON.stringify(settings),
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

export function getRuntimeWebSocketUrl() {
  if (RUNTIME_WS_URL_FROM_ENV) {
    return RUNTIME_WS_URL_FROM_ENV;
  }

  const base = new URL(RUNTIME_API_BASE_URL);
  const protocol = base.protocol === "https:" ? "wss:" : "ws:";
  return `${protocol}//${base.host}/ws/runtime`;
}
