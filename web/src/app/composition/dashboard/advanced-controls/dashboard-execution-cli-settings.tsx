import type { Dispatch, SetStateAction } from "react";

import type { RuntimeExecutionSettings } from "@/features/runtime-control/model/runtime-types";

interface DashboardExecutionCliSettingsProps {
  executionSettingsDraft: RuntimeExecutionSettings;
  setExecutionSettingsDraft: Dispatch<SetStateAction<RuntimeExecutionSettings>>;
}

export function DashboardExecutionCliSettings({
  executionSettingsDraft,
  setExecutionSettingsDraft,
}: DashboardExecutionCliSettingsProps) {
  return (
    <>
      <label className="ceo-adv-label">
        CLI 타임아웃 (ms)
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
      <label className="ceo-adv-label">
        기준 브랜치
        <input
          type="text"
          value={executionSettingsDraft.baseBranch}
          onChange={(event) =>
            setExecutionSettingsDraft((previous) => ({
              ...previous,
              baseBranch: event.target.value,
            }))
          }
          placeholder="main 또는 develop"
        />
      </label>
      <label className="ceo-adv-label ceo-adv-toggle">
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
        <span>Directive 자동 승인 ({executionSettingsDraft.directiveAutoApprove ? "켜짐" : "꺼짐"})</span>
      </label>
      <label className="ceo-adv-label">
        Codex 옵션
        <input
          type="text"
          value={executionSettingsDraft.codexExtraArgs}
          onChange={(event) =>
            setExecutionSettingsDraft((previous) => ({
              ...previous,
              codexExtraArgs: event.target.value,
            }))
          }
          placeholder="-s danger-full-access"
        />
      </label>
      <label className="ceo-adv-label">
        Claude 옵션
        <input
          type="text"
          value={executionSettingsDraft.claudeExtraArgs}
          onChange={(event) =>
            setExecutionSettingsDraft((previous) => ({
              ...previous,
              claudeExtraArgs: event.target.value,
            }))
          }
          placeholder="-p --dangerously-skip-permissions"
        />
      </label>
      <label className="ceo-adv-label">
        Gemini 옵션
        <input
          type="text"
          value={executionSettingsDraft.geminiExtraArgs}
          onChange={(event) =>
            setExecutionSettingsDraft((previous) => ({
              ...previous,
              geminiExtraArgs: event.target.value,
            }))
          }
          placeholder="-y -p"
        />
      </label>
    </>
  );
}
