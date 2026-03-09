interface ApprovalAccountFieldProps {
  label: string;
  onValueChange: (value: string) => void;
  placeholder: string;
  type: "password" | "text";
  value: string;
}

function ApprovalAccountField({
  label,
  onValueChange,
  placeholder,
  type,
  value,
}: ApprovalAccountFieldProps) {
  return (
    <label className="ceo-adv-label">
      {label}
      <input
        type={type}
        value={value}
        onChange={(event) => onValueChange(event.target.value)}
        placeholder={placeholder}
      />
    </label>
  );
}

interface ApprovalAccountUserIdFieldProps {
  approvalActor: string;
  onApprovalActorChange: (value: string) => void;
}

export function ApprovalAccountUserIdField({
  approvalActor,
  onApprovalActorChange,
}: ApprovalAccountUserIdFieldProps) {
  return (
    <ApprovalAccountField
      label="User ID"
      onValueChange={onApprovalActorChange}
      placeholder="ceo-user"
      type="text"
      value={approvalActor}
    />
  );
}

interface ApprovalAccountTokenFieldProps {
  approvalToken: string;
  onApprovalTokenChange: (value: string) => void;
}

export function ApprovalAccountTokenField({
  approvalToken,
  onApprovalTokenChange,
}: ApprovalAccountTokenFieldProps) {
  return (
    <ApprovalAccountField
      label="Token"
      onValueChange={onApprovalTokenChange}
      placeholder="AGENT_COMPANY_USER_APPROVAL_TOKEN"
      type="password"
      value={approvalToken}
    />
  );
}

export function ApprovalAccountHint() {
  return (
    <p className="ceo-adv-hint">토큰 미설정 시 User ID만으로 승인이 진행됩니다.</p>
  );
}
