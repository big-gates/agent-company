import type { RuntimeRiskLevel } from "@/features/runtime-control/model/runtime-types";

import type {
  DashboardDirectiveInputMode,
} from "@/app/composition/dashboard/directive/dashboard-directive-hero-types";
import type { DirectivePriority } from "@/app/composition/dashboard/directive/dashboard-directive-flow-types";

interface DashboardDirectiveModeToggleProps {
  isSimpleDirectiveMode: boolean;
  onSelectAdvancedMode: () => void;
  onSelectSimpleMode: () => void;
}

interface DashboardDirectiveEditorProps {
  directiveInstruction: string;
  directivePriority: DirectivePriority;
  directiveRiskLevel: RuntimeRiskLevel;
  isSimpleDirectiveMode: boolean;
  onDirectiveInstructionChange: (value: string) => void;
  onDirectivePriorityChange: (value: DirectivePriority) => void;
  onDirectiveRiskLevelChange: (value: RuntimeRiskLevel) => void;
  submitDisabled: boolean;
  submitLabel: string;
}

export function resolveDirectiveSubmitLabel({
  hasSimpleDraftReady,
  inputMode,
  isDraftPending,
  isSubmitPending,
}: {
  hasSimpleDraftReady: boolean;
  inputMode: DashboardDirectiveInputMode;
  isDraftPending: boolean;
  isSubmitPending: boolean;
}) {
  if (isSubmitPending) {
    return "실행 중...";
  }

  if (isDraftPending) {
    return "초안 생성 중...";
  }

  if (inputMode === "simple") {
    return hasSimpleDraftReady ? "▶ 초안 확인 후 실행" : "초안 생성";
  }

  return "▶ 지시 실행";
}

export function DashboardDirectiveModeToggle({
  isSimpleDirectiveMode,
  onSelectAdvancedMode,
  onSelectSimpleMode,
}: DashboardDirectiveModeToggleProps) {
  return (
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
  );
}

export function DashboardDirectiveEditor({
  directiveInstruction,
  directivePriority,
  directiveRiskLevel,
  isSimpleDirectiveMode,
  onDirectiveInstructionChange,
  onDirectivePriorityChange,
  onDirectiveRiskLevelChange,
  submitDisabled,
  submitLabel,
}: DashboardDirectiveEditorProps) {
  return (
    <>
      <label htmlFor="ceo-directive-input" className="ceo-directive-label">
        {isSimpleDirectiveMode ? "지시 내리기 (자연어)" : "지시 내리기 (고급)"}
      </label>
      <textarea
        id="ceo-directive-input"
        className="ceo-directive-textarea"
        value={directiveInstruction}
        onChange={(event) => onDirectiveInstructionChange(event.target.value)}
        placeholder={
          isSimpleDirectiveMode
            ? `예시) 결제 이탈률을 낮추기 위해 대시보드/백엔드 결제 흐름을 개선해줘.
핵심 목표만 자연어로 작성하면 서버가 scope/검증 명령 초안을 자동 생성합니다.`
            : `[WORK] 결제 이탈률 개선
- workId: new-work
- 수정 대상 파일 경로(필수): web/src/..., mcp-server/src/...
- 테스트/검증 명령(필수): npm -C web run -s typecheck, cargo test -q -p mcp-server
- 목표/DoD: 전환율 +20%, 회귀 0건`
        }
        rows={3}
      />
      <div className="ceo-directive-row">
        <select
          className="ceo-pill-select"
          value={directivePriority}
          onChange={(event) => onDirectivePriorityChange(event.target.value as DirectivePriority)}
        >
          <option value="high">🔴 긴급</option>
          <option value="medium">🟡 보통</option>
          <option value="low">🟢 일반</option>
        </select>
        <select
          className="ceo-pill-select"
          value={directiveRiskLevel}
          onChange={(event) => onDirectiveRiskLevelChange(event.target.value as RuntimeRiskLevel)}
        >
          <option value="low">위험 낮음</option>
          <option value="unknown">위험 미확인</option>
          <option value="high">위험 높음</option>
        </select>
        <button type="submit" className="ceo-directive-submit" disabled={submitDisabled}>
          {submitLabel}
        </button>
      </div>
    </>
  );
}
