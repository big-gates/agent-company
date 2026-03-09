import type { Dispatch, SetStateAction } from "react";

import type { RuntimeScalingPolicy } from "@/features/runtime-control/model/runtime-types";

interface ScalingPolicySectionProps {
  scalingPolicyDraft: RuntimeScalingPolicy;
  setScalingPolicyDraft: Dispatch<SetStateAction<RuntimeScalingPolicy>>;
  canSaveScalingPolicy: boolean;
  isSaveScalingPolicyPending: boolean;
  onSaveScalingPolicy: () => void;
  canReconcileScaling: boolean;
  isReconcileScalingPending: boolean;
  onReconcileScaling: () => void;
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
                maxMembers: Math.max(
                  previous.minMembers,
                  Number(event.target.value) || previous.minMembers,
                ),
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
