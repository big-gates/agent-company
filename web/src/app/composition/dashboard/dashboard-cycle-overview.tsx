import type { ExecutionStage, ExecutionStageStatus } from "@/features/runtime-control/model/runtime-stage";

export interface DashboardCycleStageItem {
  stage: ExecutionStage;
  label: string;
  progress: ExecutionStageStatus;
  ceoAction: string;
}

interface DashboardCycleOverviewProps {
  stages: DashboardCycleStageItem[];
  onSelectStage: (stage: ExecutionStage) => void;
  stageSummaryText: string | null;
  compoundStatusText: string;
  canApplyFollowUpDraft: boolean;
  onApplyFollowUpDraft: () => void;
  autoFollowUpEnabled: boolean;
  canEnableAutoFollowUp: boolean;
  autoFollowUpStopAfterCurrent: boolean;
  onToggleAutoFollowUp: () => void;
  autoFollowUpHintText: string | null;
}

export function DashboardCycleOverview({
  stages,
  onSelectStage,
  stageSummaryText,
  compoundStatusText,
  canApplyFollowUpDraft,
  onApplyFollowUpDraft,
  autoFollowUpEnabled,
  canEnableAutoFollowUp,
  autoFollowUpStopAfterCurrent,
  onToggleAutoFollowUp,
  autoFollowUpHintText,
}: DashboardCycleOverviewProps) {
  return (
    <>
      <div className="ceo-cycle-bar">
        {stages.map((stage, index) => (
          <div key={stage.stage} className="ceo-cycle-step-wrapper">
            <button
              type="button"
              className={`ceo-cycle-step ceo-cycle-${stage.progress}`}
              onClick={() => onSelectStage(stage.stage)}
              title={stage.ceoAction}
            >
              <span className="ceo-cycle-dot">
                {stage.progress === "done"
                  ? "✓"
                  : stage.progress === "current"
                    ? "●"
                    : String(index + 1)}
              </span>
              <span className="ceo-cycle-label">{stage.label}</span>
            </button>
            {index < stages.length - 1 && (
              <span className={`ceo-cycle-connector${stage.progress === "done" ? " ceo-cycle-connector-done" : ""}`} />
            )}
          </div>
        ))}
      </div>
      {stageSummaryText && (
        <p className="ceo-stage-summary-text">
          {stageSummaryText}
        </p>
      )}

      <div className="ceo-compound-suggest">
        <p className="ceo-compound-suggest-text">{compoundStatusText}</p>
        <div className="ceo-compound-suggest-actions">
          <button
            type="button"
            className="ceo-compound-suggest-btn"
            disabled={!canApplyFollowUpDraft}
            onClick={onApplyFollowUpDraft}
          >
            ↑ 지시로 반영
          </button>
          <button
            type="button"
            className={`ceo-compound-suggest-btn${autoFollowUpEnabled ? " ceo-compound-suggest-btn-active" : ""}`}
            disabled={!autoFollowUpEnabled && !canEnableAutoFollowUp}
            aria-pressed={autoFollowUpEnabled}
            onClick={onToggleAutoFollowUp}
          >
            {autoFollowUpEnabled
              ? autoFollowUpStopAfterCurrent
                ? "↻ 자동 연쇄 실행 ON (중지 예약)"
                : "↻ 자동 연쇄 실행 ON"
              : "↻ 자동 연쇄 실행 OFF"}
          </button>
        </div>
      </div>
      {autoFollowUpHintText && (
        <p className="ceo-feedback-meta">
          {autoFollowUpHintText}
        </p>
      )}
    </>
  );
}
