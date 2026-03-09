interface DashboardDirectiveEditorProps {
  directiveInstruction: string;
  onDirectiveInstructionChange: (value: string) => void;
  submitDisabled: boolean;
  submitLabel: string;
}

export function resolveDirectiveSubmitLabel({
  isSubmitPending,
}: {
  isSubmitPending: boolean;
}) {
  if (isSubmitPending) {
    return "실행 중...";
  }

  return "바로 실행";
}

export function DashboardDirectiveEditor({
  directiveInstruction,
  onDirectiveInstructionChange,
  submitDisabled,
  submitLabel,
}: DashboardDirectiveEditorProps) {
  return (
    <>
      <label htmlFor="ceo-directive-input" className="ceo-directive-label">
        지시 내리기
      </label>
      <textarea
        id="ceo-directive-input"
        className="ceo-directive-textarea"
        value={directiveInstruction}
        onChange={(event) => onDirectiveInstructionChange(event.target.value)}
        placeholder={`예시) Wix/Imweb처럼 사용자가 드래그앤드롭으로 홈페이지를 쉽게 만들 수 있게 개선해줘.
자연어로 목표를 적으면 서버가 워크디렉터리 구조를 분석해 코드 변경 범위와 검증 명령을 추론한 뒤 바로 실행합니다.`}
        rows={3}
      />
      <div className="ceo-directive-row">
        <button type="submit" className="ceo-directive-submit" disabled={submitDisabled}>
          {submitLabel}
        </button>
      </div>
    </>
  );
}
