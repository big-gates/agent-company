import type { Dispatch, SetStateAction } from "react";

import {
  ApprovalAccountSection,
  ExecutionSettingsSection,
  scrollToApprovalInbox,
  ScalingPolicySection,
  WorktreesSection,
} from "@/app/composition/dashboard/advanced-controls/dashboard-advanced-controls-sections";
import type {
  RuntimeExecutionSettings,
  RuntimeScalingPolicy,
  RuntimeWorktreeItem,
} from "@/features/runtime-control/model/runtime-types";

interface DashboardAdvancedControlsProps {
  showTerminalButton: boolean;
  onOpenTerminal: () => void;
  shouldShowAdvancedRecoveryWarning: boolean;
  isAdvancedOptionLocked: boolean;
  executionSettingsDraft: RuntimeExecutionSettings;
  setExecutionSettingsDraft: Dispatch<SetStateAction<RuntimeExecutionSettings>>;
  onResetExecutionSettings: () => void;
  onSaveExecutionSettings: () => void;
  isSaveExecutionSettingsPending: boolean;
  worktreeRootLabel: string;
  runtimeWorktreeItems: RuntimeWorktreeItem[];
  isRefreshingWorktrees: boolean;
  onRefreshWorktrees: () => void;
  isDeleteAllWorktreesPending: boolean;
  onDeleteAllWorktrees: () => void;
  isDeleteWorktreePending: boolean;
  onDeleteWorktree: (key: string) => void;
  scalingPolicyDraft: RuntimeScalingPolicy;
  setScalingPolicyDraft: Dispatch<SetStateAction<RuntimeScalingPolicy>>;
  canSaveScalingPolicy: boolean;
  isSaveScalingPolicyPending: boolean;
  onSaveScalingPolicy: () => void;
  canReconcileScaling: boolean;
  isReconcileScalingPending: boolean;
  onReconcileScaling: () => void;
  approvalActor: string;
  approvalToken: string;
  onApprovalActorChange: (value: string) => void;
  onApprovalTokenChange: (value: string) => void;
}

export function DashboardAdvancedControls({
  showTerminalButton,
  onOpenTerminal,
  shouldShowAdvancedRecoveryWarning,
  isAdvancedOptionLocked,
  executionSettingsDraft,
  setExecutionSettingsDraft,
  onResetExecutionSettings,
  onSaveExecutionSettings,
  isSaveExecutionSettingsPending,
  worktreeRootLabel,
  runtimeWorktreeItems,
  isRefreshingWorktrees,
  onRefreshWorktrees,
  isDeleteAllWorktreesPending,
  onDeleteAllWorktrees,
  isDeleteWorktreePending,
  onDeleteWorktree,
  scalingPolicyDraft,
  setScalingPolicyDraft,
  canSaveScalingPolicy,
  isSaveScalingPolicyPending,
  onSaveScalingPolicy,
  canReconcileScaling,
  isReconcileScalingPending,
  onReconcileScaling,
  approvalActor,
  approvalToken,
  onApprovalActorChange,
  onApprovalTokenChange,
}: DashboardAdvancedControlsProps) {
  return (
    <div className="ceo-bottom-row">
      {showTerminalButton && (
        <button
          type="button"
          className="ceo-terminal-btn"
          onClick={onOpenTerminal}
        >
          ❯_ 터미널
        </button>
      )}
      <details className="ceo-advanced-details">
        <summary className="ceo-advanced-summary">⚙ 고급 옵션 (숙련자 전용)</summary>
        <div className="ceo-advanced-body">
          <p className="ceo-adv-hint">
            자동 실행으로 해결되지 않을 때만 설정을 변경하세요.
          </p>
          {shouldShowAdvancedRecoveryWarning && (
            <p className="ceo-adv-hint">
              현재 작업은 자동 복구 중입니다. 즉시 변경보다 원인 확인을 먼저 권장합니다.
            </p>
          )}
          {isAdvancedOptionLocked && (
            <>
              <p className="ceo-adv-hint">
                승인 전결 조건이 충족되지 않아 고급 옵션 변경이 잠겨 있습니다.
              </p>
              <div className="ceo-adv-actions">
                <button
                  type="button"
                  className="ceo-btn-ghost"
                  onClick={scrollToApprovalInbox}
                >
                  승인 요청으로 이동
                </button>
              </div>
            </>
          )}

          <fieldset className="ceo-adv-gated-area" disabled={isAdvancedOptionLocked}>
            <ExecutionSettingsSection
              executionSettingsDraft={executionSettingsDraft}
              setExecutionSettingsDraft={setExecutionSettingsDraft}
              onResetExecutionSettings={onResetExecutionSettings}
              onSaveExecutionSettings={onSaveExecutionSettings}
              isSaveExecutionSettingsPending={isSaveExecutionSettingsPending}
            />
            <WorktreesSection
              worktreeRootLabel={worktreeRootLabel}
              runtimeWorktreeItems={runtimeWorktreeItems}
              isRefreshingWorktrees={isRefreshingWorktrees}
              onRefreshWorktrees={onRefreshWorktrees}
              isDeleteAllWorktreesPending={isDeleteAllWorktreesPending}
              onDeleteAllWorktrees={onDeleteAllWorktrees}
              isDeleteWorktreePending={isDeleteWorktreePending}
              onDeleteWorktree={onDeleteWorktree}
            />
            <ScalingPolicySection
              scalingPolicyDraft={scalingPolicyDraft}
              setScalingPolicyDraft={setScalingPolicyDraft}
              canSaveScalingPolicy={canSaveScalingPolicy}
              isSaveScalingPolicyPending={isSaveScalingPolicyPending}
              onSaveScalingPolicy={onSaveScalingPolicy}
              canReconcileScaling={canReconcileScaling}
              isReconcileScalingPending={isReconcileScalingPending}
              onReconcileScaling={onReconcileScaling}
            />
            <ApprovalAccountSection
              approvalActor={approvalActor}
              approvalToken={approvalToken}
              onApprovalActorChange={onApprovalActorChange}
              onApprovalTokenChange={onApprovalTokenChange}
            />
          </fieldset>
        </div>
      </details>
    </div>
  );
}
