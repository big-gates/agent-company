interface DashboardScalingPolicyActionsProps {
  canReconcileScaling: boolean;
  canSaveScalingPolicy: boolean;
  isReconcileScalingPending: boolean;
  isSaveScalingPolicyPending: boolean;
  onReconcileScaling: () => void;
  onSaveScalingPolicy: () => void;
}

export function DashboardScalingPolicyActions({
  canReconcileScaling,
  canSaveScalingPolicy,
  isReconcileScalingPending,
  isSaveScalingPolicyPending,
  onReconcileScaling,
  onSaveScalingPolicy,
}: DashboardScalingPolicyActionsProps) {
  return (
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
  );
}
