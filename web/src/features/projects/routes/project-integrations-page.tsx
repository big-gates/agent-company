import { useParams, Link } from "react-router-dom";
import { IntegrationsPage } from "@/features/projects/ui/integrations-page";

export function ProjectIntegrationsPage() {
  const { projectId } = useParams<{ projectId: string }>();

  if (!projectId) {
    return <div>Project ID is required.</div>;
  }

  return (
    <div style={{ padding: "24px", maxWidth: "1100px", margin: "0 auto" }}>
      <div style={{ display: "flex", alignItems: "center", gap: "12px", marginBottom: "24px" }}>
        <Link
          to={`/projects/${projectId}`}
          style={{
            fontSize: "0.8125rem",
            color: "var(--md-sys-color-primary, #6750a4)",
            textDecoration: "none",
          }}
        >
          Dashboard
        </Link>
        <span style={{ color: "var(--md-sys-color-on-surface-variant, #cac4d0)" }}>/</span>
        <h2 style={{ margin: 0, fontSize: "1.25rem" }}>Integrations</h2>
      </div>

      <IntegrationsPage projectId={projectId} />
    </div>
  );
}
