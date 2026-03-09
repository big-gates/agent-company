import type { Dispatch, SetStateAction } from "react";

import { DashboardExecutionCliSettings } from "@/app/composition/dashboard/advanced-controls/dashboard-execution-cli-settings";
import { DashboardExecutionReasoningSettings } from "@/app/composition/dashboard/advanced-controls/dashboard-execution-reasoning-settings";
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
      <DashboardExecutionCliSettings
        executionSettingsDraft={executionSettingsDraft}
        setExecutionSettingsDraft={setExecutionSettingsDraft}
      />
      <DashboardExecutionReasoningSettings
        executionSettingsDraft={executionSettingsDraft}
        setExecutionSettingsDraft={setExecutionSettingsDraft}
      />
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
