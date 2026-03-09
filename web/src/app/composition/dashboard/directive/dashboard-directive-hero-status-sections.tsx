interface DashboardDirectiveSuggestionProps {
  nextDirectiveSuggestionText: string | null;
  onApplyNextDirectiveSuggestion: () => void;
}

interface DashboardDirectiveFeedbackProps {
  activeExecutionMessage: string;
  directiveComplexityWarning: string | null;
  directiveMessage: string;
  hasChiefTarget: boolean;
}

interface DashboardDirectiveRuntimeControlsProps {
  isPauseRuntimePending: boolean;
  isResumeRuntimePending: boolean;
  onPauseRuntime: () => void;
  onResumeRuntime: () => void;
  runtimePaused: boolean;
  showRuntimeControls: boolean;
}

export function DashboardDirectiveSuggestion({
  nextDirectiveSuggestionText,
  onApplyNextDirectiveSuggestion,
}: DashboardDirectiveSuggestionProps) {
  if (!nextDirectiveSuggestionText) {
    return null;
  }

  return (
    <div
      style={{
        borderRadius: "8px",
        border: "1px solid rgba(251, 191, 36, 0.35)",
        background: "rgba(251, 191, 36, 0.07)",
        padding: "7px 10px",
        marginBottom: "8px",
        display: "flex",
        alignItems: "flex-start",
        gap: "7px",
      }}
    >
      <span style={{ fontSize: "13px", flexShrink: 0 }}>💡</span>
      <div style={{ flex: 1, minWidth: 0 }}>
        <div
          style={{
            fontSize: "10px",
            color: "#fbbf24",
            marginBottom: "2px",
            fontWeight: 600,
          }}
        >
          AI 제안 (이전 실패 기반)
        </div>
        <div
          style={{
            fontSize: "11px",
            color: "#e2e8f0",
            wordBreak: "break-word",
            lineHeight: 1.4,
          }}
        >
          {nextDirectiveSuggestionText}
        </div>
        <button
          type="button"
          onClick={onApplyNextDirectiveSuggestion}
          style={{
            marginTop: "5px",
            fontSize: "10px",
            padding: "2px 8px",
            borderRadius: "4px",
            border: "1px solid rgba(251, 191, 36, 0.4)",
            background: "transparent",
            color: "#fbbf24",
            cursor: "pointer",
          }}
        >
          지시창에 적용
        </button>
      </div>
    </div>
  );
}

export function DashboardDirectiveFeedback({
  activeExecutionMessage,
  directiveComplexityWarning,
  directiveMessage,
  hasChiefTarget,
}: DashboardDirectiveFeedbackProps) {
  return (
    <>
      {directiveMessage && <p className="ceo-feedback-msg">{directiveMessage}</p>}
      {directiveComplexityWarning && (
        <p className="ceo-feedback-warn">[복잡도 경고] {directiveComplexityWarning}</p>
      )}
      {activeExecutionMessage && <p className="ceo-feedback-meta">{activeExecutionMessage}</p>}
      {!hasChiefTarget && (
        <p className="ceo-feedback-warn">
          orchestrator 에이전트가 없습니다. 사이드바에서 에이전트를 먼저 생성해 주세요.
        </p>
      )}
    </>
  );
}

export function DashboardDirectiveRuntimeControls({
  isPauseRuntimePending,
  isResumeRuntimePending,
  onPauseRuntime,
  onResumeRuntime,
  runtimePaused,
  showRuntimeControls,
}: DashboardDirectiveRuntimeControlsProps) {
  if (!showRuntimeControls) {
    return null;
  }

  return (
    <div className="ceo-runtime-pause-row" style={{ display: "flex", gap: "8px", marginTop: "6px" }}>
      <button
        type="button"
        className="ceo-action-btn"
        disabled={runtimePaused || isPauseRuntimePending}
        onClick={onPauseRuntime}
        title="런타임 루프를 일시정지합니다 (진행 중인 CLI 실행은 완료됩니다)"
      >
        ⏸ 일시정지
      </button>
      <button
        type="button"
        className="ceo-action-btn"
        disabled={!runtimePaused || isResumeRuntimePending}
        onClick={onResumeRuntime}
        title="일시정지된 런타임 루프를 재개합니다"
      >
        ▶ 재개
      </button>
      {runtimePaused && (
        <span style={{ color: "#f59e0b", fontSize: "12px", alignSelf: "center" }}>
          ⏸ 런타임 일시정지 중
        </span>
      )}
    </div>
  );
}
