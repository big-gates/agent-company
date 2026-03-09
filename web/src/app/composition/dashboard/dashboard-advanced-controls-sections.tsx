import type { Dispatch, SetStateAction } from "react";

import type {
  RuntimeExecutionSettings,
  RuntimeScalingPolicy,
  RuntimeWorktreeItem,
} from "@/features/runtime-control/model/runtime-types";

export interface ExecutionSettingsSectionProps {
  executionSettingsDraft: RuntimeExecutionSettings;
  setExecutionSettingsDraft: Dispatch<SetStateAction<RuntimeExecutionSettings>>;
  onResetExecutionSettings: () => void;
  onSaveExecutionSettings: () => void;
  isSaveExecutionSettingsPending: boolean;
}

export interface WorktreesSectionProps {
  worktreeRootLabel: string;
  runtimeWorktreeItems: RuntimeWorktreeItem[];
  isRefreshingWorktrees: boolean;
  onRefreshWorktrees: () => void;
  isDeleteAllWorktreesPending: boolean;
  onDeleteAllWorktrees: () => void;
  isDeleteWorktreePending: boolean;
  onDeleteWorktree: (key: string) => void;
}

export interface ScalingPolicySectionProps {
  scalingPolicyDraft: RuntimeScalingPolicy;
  setScalingPolicyDraft: Dispatch<SetStateAction<RuntimeScalingPolicy>>;
  canSaveScalingPolicy: boolean;
  isSaveScalingPolicyPending: boolean;
  onSaveScalingPolicy: () => void;
  canReconcileScaling: boolean;
  isReconcileScalingPending: boolean;
  onReconcileScaling: () => void;
}

export interface ApprovalAccountSectionProps {
  approvalActor: string;
  approvalToken: string;
  onApprovalActorChange: (value: string) => void;
  onApprovalTokenChange: (value: string) => void;
}

export function scrollToApprovalInbox() {
  document
    .querySelector(".ceo-inbox-section")
    ?.scrollIntoView({ behavior: "smooth", block: "start" });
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
      <p className="ceo-adv-title" style={{ marginTop: "12px" }}>추론 엔진 (Phase R1-R3)</p>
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

export function WorktreesSection({
  worktreeRootLabel,
  runtimeWorktreeItems,
  isRefreshingWorktrees,
  onRefreshWorktrees,
  isDeleteAllWorktreesPending,
  onDeleteAllWorktrees,
  isDeleteWorktreePending,
  onDeleteWorktree,
}: WorktreesSectionProps) {
  return (
    <div className="ceo-adv-section">
      <p className="ceo-adv-title">작업 워크트리</p>
      <p className="ceo-adv-hint">생성 위치: {worktreeRootLabel}</p>
      <div className="ceo-adv-actions">
        <button
          type="button"
          className="ceo-btn-ghost"
          onClick={onRefreshWorktrees}
          disabled={isRefreshingWorktrees}
        >
          {isRefreshingWorktrees ? "조회 중..." : "목록 새로고침"}
        </button>
        <button
          type="button"
          className="ceo-btn-danger"
          onClick={onDeleteAllWorktrees}
          disabled={isDeleteAllWorktreesPending || runtimeWorktreeItems.length === 0}
        >
          {isDeleteAllWorktreesPending ? "정리 중..." : "전체 삭제"}
        </button>
      </div>

      {runtimeWorktreeItems.length === 0 ? (
        <p className="ceo-adv-hint">현재 남아있는 작업 워크트리가 없습니다.</p>
      ) : (
        <div className="ceo-worktree-list">
          {runtimeWorktreeItems.map((item) => (
            <div key={item.key} className="ceo-worktree-item">
              <div className="ceo-worktree-meta">
                <code>{item.key}</code>
                <span>{item.branch || "-"}</span>
                <span>{item.head || "-"}</span>
              </div>
              <button
                type="button"
                className="ceo-btn-danger"
                onClick={() => onDeleteWorktree(item.key)}
                disabled={isDeleteWorktreePending}
              >
                삭제
              </button>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

export function ScalingPolicySection({
  scalingPolicyDraft,
  setScalingPolicyDraft,
  canSaveScalingPolicy,
  isSaveScalingPolicyPending,
  onSaveScalingPolicy,
  canReconcileScaling,
  isReconcileScalingPending,
  onReconcileScaling,
}: ScalingPolicySectionProps) {
  return (
    <div className="ceo-adv-section">
      <p className="ceo-adv-title">스케일링 정책</p>
      <div className="ceo-adv-grid">
        <label className="ceo-adv-label">
          최소 인원
          <input
            type="number"
            min={0}
            value={scalingPolicyDraft.minMembers}
            onChange={(event) =>
              setScalingPolicyDraft((previous) => ({
                ...previous,
                minMembers: Math.max(0, Number(event.target.value) || 0),
              }))
            }
          />
        </label>
        <label className="ceo-adv-label">
          최대 인원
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
        <label className="ceo-adv-label">
          처리량/인원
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
        <label className="ceo-adv-label">
          평가 주기 (초)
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
        <label className="ceo-adv-label">
          쿨다운 (초)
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
      <div className="ceo-adv-actions">
        <button
          type="button"
          className="ceo-btn-ghost"
          onClick={onSaveScalingPolicy}
          disabled={!canSaveScalingPolicy || isSaveScalingPolicyPending}
        >
          {isSaveScalingPolicyPending ? "저장 중..." : "정책 저장"}
        </button>
        <button
          type="button"
          className="ceo-btn-primary"
          onClick={onReconcileScaling}
          disabled={!canReconcileScaling || isReconcileScalingPending}
        >
          {isReconcileScalingPending ? "처리 중..." : "Reconcile"}
        </button>
      </div>
    </div>
  );
}

export function ApprovalAccountSection({
  approvalActor,
  approvalToken,
  onApprovalActorChange,
  onApprovalTokenChange,
}: ApprovalAccountSectionProps) {
  return (
    <div className="ceo-adv-section">
      <p className="ceo-adv-title">CEO 승인 계정</p>
      <label className="ceo-adv-label">
        User ID
        <input
          type="text"
          value={approvalActor}
          onChange={(event) => onApprovalActorChange(event.target.value)}
          placeholder="ceo-user"
        />
      </label>
      <label className="ceo-adv-label">
        Token
        <input
          type="password"
          value={approvalToken}
          onChange={(event) => onApprovalTokenChange(event.target.value)}
          placeholder="AGENT_COMPANY_USER_APPROVAL_TOKEN"
        />
      </label>
      <p className="ceo-adv-hint">토큰 미설정 시 User ID만으로 승인이 진행됩니다.</p>
    </div>
  );
}
