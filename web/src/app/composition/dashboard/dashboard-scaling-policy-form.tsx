import type { Dispatch, SetStateAction } from "react";

import type { RuntimeScalingPolicy } from "@/features/runtime-control/model/runtime-types";

interface DashboardScalingPolicyFormProps {
  scalingPolicyDraft: RuntimeScalingPolicy;
  setScalingPolicyDraft: Dispatch<SetStateAction<RuntimeScalingPolicy>>;
}

export function DashboardScalingPolicyForm({
  scalingPolicyDraft,
  setScalingPolicyDraft,
}: DashboardScalingPolicyFormProps) {
  return (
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
  );
}
