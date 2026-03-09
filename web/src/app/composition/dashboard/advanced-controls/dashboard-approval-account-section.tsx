import {
  ApprovalAccountHint,
  ApprovalAccountTokenField,
  ApprovalAccountUserIdField,
} from "@/app/composition/dashboard/advanced-controls/dashboard-approval-account-section-fields";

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
      <ApprovalAccountUserIdField
        approvalActor={approvalActor}
        onApprovalActorChange={onApprovalActorChange}
      />
      <ApprovalAccountTokenField
        approvalToken={approvalToken}
        onApprovalTokenChange={onApprovalTokenChange}
      />
      <ApprovalAccountHint />
    </div>
  );
}
