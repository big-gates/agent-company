interface ApprovalAccountSectionProps {
  approvalActor: string;
  approvalToken: string;
  onApprovalActorChange: (value: string) => void;
  onApprovalTokenChange: (value: string) => void;
}

export function ApprovalAccountSection({
  approvalActor,
  approvalToken,
  onApprovalActorChange,
  onApprovalTokenChange,
}: ApprovalAccountSectionProps) {
  return (
    <div className="ceo-adv-section">
      <p className="ceo-adv-title">CEO 승인 계정</p>
      <label className="ceo-adv-label">
        User ID
        <input
          type="text"
          value={approvalActor}
          onChange={(event) => onApprovalActorChange(event.target.value)}
          placeholder="ceo-user"
        />
      </label>
      <label className="ceo-adv-label">
        Token
        <input
          type="password"
          value={approvalToken}
          onChange={(event) => onApprovalTokenChange(event.target.value)}
          placeholder="AGENT_COMPANY_USER_APPROVAL_TOKEN"
        />
      </label>
      <p className="ceo-adv-hint">토큰 미설정 시 User ID만으로 승인이 진행됩니다.</p>
    </div>
  );
}
