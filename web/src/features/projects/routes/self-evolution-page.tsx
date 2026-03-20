import { useParams, Link } from "react-router-dom";
import { SelfEvolutionDashboard } from "../ui/self-evolution-dashboard";

export function SelfEvolutionPage() {
  const { projectId } = useParams<{ projectId: string }>();

  if (!projectId) {
    return <p>Missing project ID</p>;
  }

  return (
    <div style={{ padding: "24px", maxWidth: "1200px", margin: "0 auto" }}>
      <div style={{ marginBottom: "16px" }}>
        <Link
          to={`/projects/${projectId}`}
          style={{ color: "var(--md-sys-color-primary, #90caf9)", textDecoration: "none" }}
        >
          &larr; Back to Dashboard
        </Link>
      </div>
      <h2 style={{ margin: "0 0 16px 0" }}>Self-Evolution Dashboard</h2>
      <SelfEvolutionDashboard projectId={projectId} />
    </div>
  );
}
