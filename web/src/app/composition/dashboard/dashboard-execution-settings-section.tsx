import type { Dispatch, SetStateAction } from "react";

import type { RuntimeExecutionSettings } from "@/features/runtime-control/model/runtime-types";

interface ExecutionSettingsSectionProps {
  executionSettingsDraft: RuntimeExecutionSettings;
  setExecutionSettingsDraft: Dispatch<SetStateAction<RuntimeExecutionSettings>>;
  onResetExecutionSettings: () => void;
  onSaveExecutionSettings: () => void;
  isSaveExecutionSettingsPending: boolean;
}

export function ExecutionSettingsSection({
  executionSettingsDraft,
  setExecutionSettingsDraft,
  onResetExecutionSettings,
  onSaveExecutionSettings,
  isSaveExecutionSettingsPending,
}: ExecutionSettingsSectionProps) {
  return (
    <div className="ceo-adv-section">
      <p className="ceo-adv-title">실행 설정</p>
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
      <div className="ceo-adv-actions">
        <button
          type="button"
          className="ceo-btn-ghost"
          onClick={onResetExecutionSettings}
          disabled={isSaveExecutionSettingsPending}
        >
          되돌리기
        </button>
        <button
          type="button"
          className="ceo-btn-primary"
          onClick={onSaveExecutionSettings}
          disabled={isSaveExecutionSettingsPending}
        >
          {isSaveExecutionSettingsPending ? "저장 중..." : "저장"}
        </button>
      </div>
    </div>
  );
}
