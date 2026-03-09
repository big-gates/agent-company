import type { Dispatch, SetStateAction } from "react";

import type { RuntimeExecutionSettings } from "@/features/runtime-control/model/runtime-types";

interface DashboardExecutionReasoningSettingsProps {
  executionSettingsDraft: RuntimeExecutionSettings;
  setExecutionSettingsDraft: Dispatch<SetStateAction<RuntimeExecutionSettings>>;
}

export function DashboardExecutionReasoningSettings({
  executionSettingsDraft,
  setExecutionSettingsDraft,
}: DashboardExecutionReasoningSettingsProps) {
  return (
    <>
      <p className="ceo-adv-title" style={{ marginTop: "12px" }}>
        추론 엔진 (Phase R1-R3)
      </p>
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
    </>
  );
}
