import {
  requestRuntimeJson,
} from "@/shared/api/runtime-client";

export interface RuntimeWorkspaceSettings {
  workdir: string | null;
  workdirs: string[];
  settingsPath: string;
}

interface RuntimeWorkspaceSettingsPayload extends RuntimeWorkspaceSettings {
  execution?: unknown;
}

function toWorkspaceSettings(
  payload: RuntimeWorkspaceSettingsPayload,
): RuntimeWorkspaceSettings {
  return {
    workdir: payload.workdir,
    workdirs: payload.workdirs,
    settingsPath: payload.settingsPath,
  };
}

export async function getRuntimeWorkspaceSettings() {
  const payload = await requestRuntimeJson<RuntimeWorkspaceSettingsPayload>(
    "/api/runtime/settings",
  );
  return toWorkspaceSettings(payload);
}

export async function saveRuntimeWorkspaceSettings(
  request: Pick<RuntimeWorkspaceSettings, "workdir" | "workdirs">,
) {
  const payload = await requestRuntimeJson<RuntimeWorkspaceSettingsPayload>(
    "/api/runtime/settings",
    {
      method: "POST",
      body: JSON.stringify(request),
    },
  );
  return toWorkspaceSettings(payload);
}
