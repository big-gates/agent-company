import type { Dispatch, SetStateAction } from "react";

import { DashboardScalingPolicyActions } from "@/app/composition/dashboard/advanced-controls/dashboard-scaling-policy-actions";
import { DashboardScalingPolicyForm } from "@/app/composition/dashboard/advanced-controls/dashboard-scaling-policy-form";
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
      <DashboardScalingPolicyForm
        scalingPolicyDraft={scalingPolicyDraft}
        setScalingPolicyDraft={setScalingPolicyDraft}
      />
      <DashboardScalingPolicyActions
        canReconcileScaling={canReconcileScaling}
        canSaveScalingPolicy={canSaveScalingPolicy}
        isReconcileScalingPending={isReconcileScalingPending}
        isSaveScalingPolicyPending={isSaveScalingPolicyPending}
        onReconcileScaling={onReconcileScaling}
        onSaveScalingPolicy={onSaveScalingPolicy}
      />
    </div>
  );
}
