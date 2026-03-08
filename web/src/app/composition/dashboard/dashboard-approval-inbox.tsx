type DashboardApprovalBlockedGuide = {
  typeLabel: string;
  headline: string;
  businessCause: string;
  reasonSummary: string;
  actions: string[];
  directiveTemplate: string;
};

export interface DashboardApprovalInboxItem {
  id: string;
  level: string;
  stageLabel: string;
  updatedAgo: string;
  title: string;
  workId: string;
  isUserApprovalNeeded: boolean;
  blockedGuide: DashboardApprovalBlockedGuide | null;
  canApprove: boolean;
  isApproving: boolean;
  onDraftDirective: () => void;
  onApprove: () => void;
}

interface DashboardApprovalInboxProps {
  items: DashboardApprovalInboxItem[];
}

export function DashboardApprovalInbox({ items }: DashboardApprovalInboxProps) {
  if (items.length === 0) {
    return null;
  }

  return (
    <section className="ceo-inbox-section">
      <header className="ceo-section-header">
        <span>🔔 승인 필요</span>
        <span className="ceo-badge ceo-badge-orange">{items.length}</span>
      </header>
      <div className="ceo-approval-list">
        {items.map((item) => (
          <article key={item.id} className={`ceo-approval-item ceo-approval-level-${item.level}`}>
            <div className="ceo-approval-meta">
              <span className={`ceo-stage-tag ceo-stage-tag-${item.level}`}>
                {item.stageLabel}
              </span>
              <span className="ceo-approval-time">{item.updatedAgo}</span>
            </div>
            <p className="ceo-approval-title">{item.title}</p>
            {item.isUserApprovalNeeded && (
              <p className="ceo-approval-user-badge">CEO 최종 승인 필요</p>
            )}
            {item.blockedGuide && (
              <section className="ceo-blocked-guide" aria-label={`${item.workId} 차단 가이드`}>
                <p className="ceo-blocked-guide-title">{item.blockedGuide.headline}</p>
                <p className="ceo-blocked-reason">
                  유형: <span>{item.blockedGuide.typeLabel}</span>
                </p>
                <p className="ceo-blocked-cause">{item.blockedGuide.businessCause}</p>
                <p className="ceo-blocked-reason">
                  원인 로그: <span>{item.blockedGuide.reasonSummary}</span>
                </p>
                <p className="ceo-blocked-guide-subtitle">해결 순서</p>
                <ol className="ceo-blocked-steps">
                  {item.blockedGuide.actions.map((action, index) => (
                    <li key={`${item.id}-blocked-step-${index}`}>{action}</li>
                  ))}
                </ol>
                <p className="ceo-blocked-guide-subtitle">지시 템플릿</p>
                <pre className="ceo-blocked-template">{item.blockedGuide.directiveTemplate}</pre>
              </section>
            )}
            <div className="ceo-approval-actions">
              <button
                type="button"
                className="ceo-btn-ghost"
                onClick={item.onDraftDirective}
              >
                지시 작성
              </button>
              <button
                type="button"
                className="ceo-btn-approve"
                onClick={item.onApprove}
                disabled={!item.canApprove || item.isApproving}
              >
                {item.isApproving ? "처리 중..." : "승인 →"}
              </button>
            </div>
          </article>
        ))}
      </div>
    </section>
  );
}
