import type {
  RuntimeDirectiveDraftResponse,
  RuntimeRiskLevel,
} from "@/features/runtime-control/model/runtime-types";

export type DashboardDirectiveInputMode = "simple" | "advanced";

export interface SimpleDirectiveDraftEditable {
  goal: string;
  targetFilesText: string;
  verificationCommandsText: string;
  nonGoalsText: string;
}

export interface SimpleDraftChecklist {
  scopeReviewed: boolean;
  verificationReviewed: boolean;
}

export const EMPTY_SIMPLE_DRAFT_CHECKLIST: SimpleDraftChecklist = {
  scopeReviewed: false,
  verificationReviewed: false,
};

type DirectivePriority = "low" | "medium" | "high";

interface DashboardDirectiveHeroProps {
  hasChiefTarget: boolean;
  isSimpleDirectiveMode: boolean;
  directiveInstruction: string;
  directivePriority: DirectivePriority;
  directiveRiskLevel: RuntimeRiskLevel;
  nextDirectiveSuggestionText: string | null;
  onApplyNextDirectiveSuggestion: () => void;
  onSelectSimpleMode: () => void;
  onSelectAdvancedMode: () => void;
  onDirectiveInstructionChange: (value: string) => void;
  onDirectivePriorityChange: (value: DirectivePriority) => void;
  onDirectiveRiskLevelChange: (value: RuntimeRiskLevel) => void;
  onSubmit: () => void;
  simpleDirectiveDraft: RuntimeDirectiveDraftResponse | null;
  simpleDirectiveDraftEdit: SimpleDirectiveDraftEditable | null;
  simpleDraftChecklist: SimpleDraftChecklist;
  onSimpleDraftGoalChange: (value: string) => void;
  onSimpleDraftTargetFilesChange: (value: string) => void;
  onSimpleDraftVerificationCommandsChange: (value: string) => void;
  onSimpleDraftNonGoalsChange: (value: string) => void;
  onScopeReviewedChange: (checked: boolean) => void;
  onVerificationReviewedChange: (checked: boolean) => void;
  onRegenerateSimpleDraft: () => void;
  canRegenerateSimpleDraft: boolean;
  hasSimpleDraftReady: boolean;
  canSubmitSimpleDraft: boolean;
  isSubmitPending: boolean;
  isDraftPending: boolean;
  submitDisabled: boolean;
  directiveMessage: string;
  directiveComplexityWarning: string | null;
  activeExecutionMessage: string;
  showRuntimeControls: boolean;
  runtimePaused: boolean;
  isPauseRuntimePending: boolean;
  isResumeRuntimePending: boolean;
  onPauseRuntime: () => void;
  onResumeRuntime: () => void;
}

function resolveDirectiveSubmitLabel({
  isSubmitPending,
  isDraftPending,
  isSimpleDirectiveMode,
  hasSimpleDraftReady,
}: Pick<
  DashboardDirectiveHeroProps,
  "isSubmitPending" | "isDraftPending" | "isSimpleDirectiveMode" | "hasSimpleDraftReady"
>) {
  if (isSubmitPending) {
    return "실행 중...";
  }

  if (isDraftPending) {
    return "초안 생성 중...";
  }

  if (isSimpleDirectiveMode) {
    return hasSimpleDraftReady ? "▶ 초안 확인 후 실행" : "초안 생성";
  }

  return "▶ 지시 실행";
}

export function DashboardDirectiveHero({
  hasChiefTarget,
  isSimpleDirectiveMode,
  directiveInstruction,
  directivePriority,
  directiveRiskLevel,
  nextDirectiveSuggestionText,
  onApplyNextDirectiveSuggestion,
  onSelectSimpleMode,
  onSelectAdvancedMode,
  onDirectiveInstructionChange,
  onDirectivePriorityChange,
  onDirectiveRiskLevelChange,
  onSubmit,
  simpleDirectiveDraft,
  simpleDirectiveDraftEdit,
  simpleDraftChecklist,
  onSimpleDraftGoalChange,
  onSimpleDraftTargetFilesChange,
  onSimpleDraftVerificationCommandsChange,
  onSimpleDraftNonGoalsChange,
  onScopeReviewedChange,
  onVerificationReviewedChange,
  onRegenerateSimpleDraft,
  canRegenerateSimpleDraft,
  hasSimpleDraftReady,
  canSubmitSimpleDraft,
  isSubmitPending,
  isDraftPending,
  submitDisabled,
  directiveMessage,
  directiveComplexityWarning,
  activeExecutionMessage,
  showRuntimeControls,
  runtimePaused,
  isPauseRuntimePending,
  isResumeRuntimePending,
  onPauseRuntime,
  onResumeRuntime,
}: DashboardDirectiveHeroProps) {
  const submitLabel = resolveDirectiveSubmitLabel({
    isSubmitPending,
    isDraftPending,
    isSimpleDirectiveMode,
    hasSimpleDraftReady,
  });

  return (
    <form
      className="ceo-directive-hero"
      onSubmit={(event) => {
        event.preventDefault();
        onSubmit();
      }}
    >
      <div className="ceo-directive-mode-row">
        <button
          type="button"
          className={`ceo-directive-mode-button${isSimpleDirectiveMode ? " is-active" : ""}`}
          onClick={onSelectSimpleMode}
        >
          간단 모드
        </button>
        <button
          type="button"
          className={`ceo-directive-mode-button${!isSimpleDirectiveMode ? " is-active" : ""}`}
          onClick={onSelectAdvancedMode}
        >
          고급 모드
        </button>
      </div>

      {nextDirectiveSuggestionText && (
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
      )}

      <label htmlFor="ceo-directive-input" className="ceo-directive-label">
        {isSimpleDirectiveMode ? "지시 내리기 (자연어)" : "지시 내리기 (고급)"}
      </label>
      <textarea
        id="ceo-directive-input"
        className="ceo-directive-textarea"
        value={directiveInstruction}
        onChange={(event) => onDirectiveInstructionChange(event.target.value)}
        placeholder={isSimpleDirectiveMode
          ? `예시) 결제 이탈률을 낮추기 위해 대시보드/백엔드 결제 흐름을 개선해줘.
핵심 목표만 자연어로 작성하면 서버가 scope/검증 명령 초안을 자동 생성합니다.`
          : `[WORK] 결제 이탈률 개선
- workId: new-work
- 수정 대상 파일 경로(필수): web/src/..., mcp-server/src/...
- 테스트/검증 명령(필수): npm -C web run -s typecheck, cargo test -q -p mcp-server
- 목표/DoD: 전환율 +20%, 회귀 0건`}
        rows={3}
      />
      <div className="ceo-directive-row">
        <select
          className="ceo-pill-select"
          value={directivePriority}
          onChange={(event) =>
            onDirectivePriorityChange(event.target.value as DirectivePriority)
          }
        >
          <option value="high">🔴 긴급</option>
          <option value="medium">🟡 보통</option>
          <option value="low">🟢 일반</option>
        </select>
        <select
          className="ceo-pill-select"
          value={directiveRiskLevel}
          onChange={(event) =>
            onDirectiveRiskLevelChange(event.target.value as RuntimeRiskLevel)
          }
        >
          <option value="low">위험 낮음</option>
          <option value="unknown">위험 미확인</option>
          <option value="high">위험 높음</option>
        </select>
        <button
          type="submit"
          className="ceo-directive-submit"
          disabled={submitDisabled}
        >
          {submitLabel}
        </button>
      </div>

      {isSimpleDirectiveMode && simpleDirectiveDraft && simpleDirectiveDraftEdit && (
        <section className="ceo-simple-draft-preview">
          <p className="ceo-feedback-meta">자동 생성 초안 (수정 가능)</p>
          <label className="ceo-simple-draft-label" htmlFor="ceo-simple-goal">
            Goal
          </label>
          <input
            id="ceo-simple-goal"
            className="ceo-simple-draft-input"
            value={simpleDirectiveDraftEdit.goal}
            onChange={(event) => onSimpleDraftGoalChange(event.target.value)}
            placeholder="이번 지시의 핵심 목표"
          />
          <label className="ceo-simple-draft-label" htmlFor="ceo-simple-scope">
            Scope (한 줄 1개)
          </label>
          <textarea
            id="ceo-simple-scope"
            className="ceo-simple-draft-textarea"
            rows={3}
            value={simpleDirectiveDraftEdit.targetFilesText}
            onChange={(event) => onSimpleDraftTargetFilesChange(event.target.value)}
          />
          <label className="ceo-simple-draft-label" htmlFor="ceo-simple-verify">
            Verification Commands (한 줄 1개)
          </label>
          <textarea
            id="ceo-simple-verify"
            className="ceo-simple-draft-textarea"
            rows={3}
            value={simpleDirectiveDraftEdit.verificationCommandsText}
            onChange={(event) => onSimpleDraftVerificationCommandsChange(event.target.value)}
          />
          <label className="ceo-simple-draft-label" htmlFor="ceo-simple-non-goals">
            Non-Goals (한 줄 1개)
          </label>
          <textarea
            id="ceo-simple-non-goals"
            className="ceo-simple-draft-textarea"
            rows={3}
            value={simpleDirectiveDraftEdit.nonGoalsText}
            onChange={(event) => onSimpleDraftNonGoalsChange(event.target.value)}
          />
          <p className="ceo-feedback-meta">
            {simpleDirectiveDraft.previewSummary ??
              `예상 소요 ${simpleDirectiveDraft.estimatedMinutes ?? "-"}분 · 수정 범위 ${simpleDirectiveDraft.targetFiles.length}개 · 검증 명령 ${simpleDirectiveDraft.verificationCommands.length}개`}
          </p>
          {simpleDirectiveDraft.estimatedCycles != null && (
            <div
              style={{
                display: "flex",
                gap: "8px",
                alignItems: "center",
                padding: "5px 8px",
                borderRadius: "6px",
                background: "#0f172a",
                fontSize: "11px",
                color: "#94a3b8",
              }}
            >
              <span>🔍 유사 사례 {simpleDirectiveDraft.similarEpisodesCount}건</span>
              <span style={{ color: "#64748b" }}>·</span>
              <span>
                예상 사이클{" "}
                <span
                  style={{
                    fontWeight: 700,
                    color:
                      (simpleDirectiveDraft.estimatedCycles ?? 1) <= 1
                        ? "#34d399"
                        : (simpleDirectiveDraft.estimatedCycles ?? 1) <= 2
                          ? "#fbbf24"
                          : "#f87171",
                  }}
                >
                  {simpleDirectiveDraft.estimatedCycles}회
                </span>
              </span>
              {simpleDirectiveDraft.similarFailureRate != null && (
                <>
                  <span style={{ color: "#64748b" }}>·</span>
                  <span>
                    유사 사례 실패율{" "}
                    <span
                      style={{
                        fontWeight: 600,
                        color:
                          simpleDirectiveDraft.similarFailureRate > 0.5
                            ? "#f87171"
                            : simpleDirectiveDraft.similarFailureRate > 0.2
                              ? "#fbbf24"
                              : "#34d399",
                      }}
                    >
                      {(simpleDirectiveDraft.similarFailureRate * 100).toFixed(0)}%
                    </span>
                  </span>
                </>
              )}
            </div>
          )}
          <label
            className="ceo-simple-draft-label"
            style={{ display: "flex", gap: "8px", alignItems: "center" }}
          >
            <input
              type="checkbox"
              checked={simpleDraftChecklist.scopeReviewed}
              onChange={(event) => onScopeReviewedChange(event.target.checked)}
            />
            {(simpleDirectiveDraft.checklistItems && simpleDirectiveDraft.checklistItems[0]) ||
              "Scope(targetFiles) 경로를 확인했습니다."}
          </label>
          <label
            className="ceo-simple-draft-label"
            style={{ display: "flex", gap: "8px", alignItems: "center" }}
          >
            <input
              type="checkbox"
              checked={simpleDraftChecklist.verificationReviewed}
              onChange={(event) =>
                onVerificationReviewedChange(event.target.checked)
              }
            />
            {(simpleDirectiveDraft.checklistItems && simpleDirectiveDraft.checklistItems[1]) ||
              "Verification commands를 실행 가능한 명령으로 확인했습니다."}
          </label>
          {simpleDirectiveDraft.notices && simpleDirectiveDraft.notices.length > 0 && (
            <p className="ceo-feedback-meta">
              자동 보강: {simpleDirectiveDraft.notices.join(" / ")}
            </p>
          )}
          <div className="ceo-simple-draft-actions">
            <button
              type="button"
              className="ceo-simple-draft-regen"
              onClick={onRegenerateSimpleDraft}
              disabled={!canRegenerateSimpleDraft}
            >
              초안 다시 생성
            </button>
          </div>
        </section>
      )}

      {directiveMessage && <p className="ceo-feedback-msg">{directiveMessage}</p>}
      {directiveComplexityWarning && (
        <p className="ceo-feedback-warn">[복잡도 경고] {directiveComplexityWarning}</p>
      )}
      {activeExecutionMessage && <p className="ceo-feedback-meta">{activeExecutionMessage}</p>}
      {showRuntimeControls && (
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
      )}
      {!hasChiefTarget && (
        <p className="ceo-feedback-warn">
          orchestrator 에이전트가 없습니다. 사이드바에서 에이전트를 먼저 생성해 주세요.
        </p>
      )}
    </form>
  );
}
