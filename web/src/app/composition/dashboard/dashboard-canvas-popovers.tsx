import { Suspense, lazy } from "react";

const AgentCreateFormLazy = lazy(async () => {
  const module = await import("@/features/agent-management/ui/agent-create-form");
  return { default: module.AgentCreateForm };
});

const OrganizationPageLazy = lazy(async () => {
  const module = await import("@/features/organization/routes/organization-page");
  return { default: module.OrganizationPage };
});

interface DashboardAddAgentPopoverProps {
  isOpen: boolean;
  onClose: () => void;
}

export function DashboardAddAgentPopover({
  isOpen,
  onClose,
}: DashboardAddAgentPopoverProps) {
  if (!isOpen) {
    return null;
  }

  return (
    <section
      className="section-card add-agent-popover"
      style={{
        position: "absolute",
        top: "60px",
        right: "0",
        zIndex: 370,
        width: "400px",
        maxWidth: "calc(100vw - 48px)",
        animation: "fadeIn 0.2s ease-out",
      }}
    >
      <div className="add-agent-popover-header">
        <h3>새 에이전트 생성</h3>
        <button
          type="button"
          className="add-agent-popover-close"
          onClick={onClose}
        >
          ×
        </button>
      </div>
      <Suspense
        fallback={
          <p className="ceo-feedback-meta" style={{ margin: "8px 0 0" }}>
            생성 폼 로딩 중...
          </p>
        }
      >
        <AgentCreateFormLazy onSuccess={onClose} />
      </Suspense>
    </section>
  );
}

interface DashboardOrganizationPopoverProps {
  isOpen: boolean;
  onClose: () => void;
}

export function DashboardOrganizationPopover({
  isOpen,
  onClose,
}: DashboardOrganizationPopoverProps) {
  if (!isOpen) {
    return null;
  }

  return (
    <section
      className="section-card"
      style={{
        position: "absolute",
        top: "60px",
        right: "0",
        width: "min(1200px, 95vw)",
        maxHeight: "calc(100vh - 100px)",
        overflowY: "auto",
        overscrollBehavior: "contain",
        zIndex: 380,
        padding: 0,
        animation: "fadeIn 0.2s ease-out",
        boxShadow: "0 20px 60px rgba(0, 0, 0, 0.6)",
        border: "1px solid rgba(255, 255, 255, 0.1)",
      }}
    >
      <div
        style={{
          position: "sticky",
          top: 0,
          right: 0,
          zIndex: 310,
          display: "flex",
          justifyContent: "flex-end",
          padding: "16px 20px 0 0",
        }}
      >
        <button
          type="button"
          className="add-agent-popover-close"
          onClick={onClose}
        >
          ×
        </button>
      </div>
      <div style={{ marginTop: "-40px" }}>
        <Suspense
          fallback={
            <div style={{ padding: "24px", color: "#cbd5f5" }}>
              조직도를 불러오는 중...
            </div>
          }
        >
          <OrganizationPageLazy />
        </Suspense>
      </div>
    </section>
  );
}
