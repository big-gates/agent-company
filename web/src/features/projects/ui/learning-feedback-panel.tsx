import { useQuery } from "@tanstack/react-query";
import { getRoutingFeedback } from "@/shared/api/project-api";
import { projectQueryKeys } from "@/shared/api/project-query-keys";
import type { RoutingFeedback, RoutingSuggestion } from "@/shared/types/project-types";

interface LearningFeedbackPanelProps {
  projectId: string;
}

function SuggestionCard({ suggestion }: { suggestion: RoutingSuggestion }) {
  const confidencePct = Math.round(suggestion.confidence * 100);
  return (
    <div style={{
      padding: "0.75rem", borderRadius: "0.5rem",
      border: "1px solid var(--md-sys-color-outline-variant)",
      marginBottom: "0.5rem",
    }}>
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginBottom: "0.375rem" }}>
        <span style={{ fontWeight: 600, fontSize: "0.8125rem" }}>{suggestion.category}</span>
        <span style={{
          fontSize: "0.6875rem", padding: "0.125rem 0.5rem",
          borderRadius: "1rem",
          backgroundColor: confidencePct >= 80 ? "#dcfce7" : "#fef9c3",
          color: confidencePct >= 80 ? "#166534" : "#854d0e",
        }}>
          {confidencePct}% confidence
        </span>
      </div>
      <div style={{ fontSize: "0.75rem", marginBottom: "0.25rem" }}>
        <span style={{ color: "var(--md-sys-color-on-surface-variant)" }}>{suggestion.current_model}</span>
        <span style={{ margin: "0 0.375rem" }}>&rarr;</span>
        <span style={{ fontWeight: 600, color: "#3b82f6" }}>{suggestion.suggested_model}</span>
      </div>
      <div style={{ fontSize: "0.6875rem", color: "var(--md-sys-color-on-surface-variant)" }}>
        {suggestion.reason} ({suggestion.evidence_tasks} tasks)
      </div>
    </div>
  );
}

export function LearningFeedbackPanel({ projectId }: LearningFeedbackPanelProps) {
  const { data: feedback, isLoading } = useQuery({
    queryKey: projectQueryKeys.learningFeedback.routing(projectId),
    queryFn: () => getRoutingFeedback(projectId),
  });

  if (isLoading) {
    return <div style={{ padding: "1rem", color: "var(--md-sys-color-on-surface-variant)" }}>Analyzing episodes...</div>;
  }

  if (!feedback) {
    return <div style={{ padding: "1rem", color: "var(--md-sys-color-on-surface-variant)" }}>No feedback data available.</div>;
  }

  return (
    <div style={{ padding: "1rem" }}>
      <div style={{ fontWeight: 700, fontSize: "0.9375rem", marginBottom: "0.75rem" }}>
        Learning Feedback
      </div>

      <div style={{ fontSize: "0.75rem", color: "var(--md-sys-color-on-surface-variant)", marginBottom: "1rem" }}>
        Based on {feedback.episode_count} episodes
      </div>

      {feedback.model_performance.length > 0 && (
        <div style={{ marginBottom: "1rem" }}>
          <div style={{ fontWeight: 600, fontSize: "0.8125rem", marginBottom: "0.5rem" }}>Model Performance</div>
          <div style={{ display: "grid", gridTemplateColumns: "repeat(auto-fill, minmax(12rem, 1fr))", gap: "0.5rem" }}>
            {feedback.model_performance.map((mp, i) => (
              <div key={i} style={{ padding: "0.5rem", borderRadius: "0.375rem", backgroundColor: "var(--md-sys-color-surface-variant)" }}>
                <div style={{ fontWeight: 600, fontSize: "0.75rem" }}>{mp.model_id}</div>
                <div style={{ fontSize: "0.6875rem", color: "var(--md-sys-color-on-surface-variant)" }}>{mp.category}</div>
                <div style={{ fontSize: "0.75rem", marginTop: "0.25rem" }}>
                  {Math.round(mp.success_rate * 100)}% success, {Math.round(mp.avg_quality * 100)}/100 quality
                </div>
                <div style={{ fontSize: "0.6875rem" }}>{mp.task_count} tasks, avg {mp.avg_duration_sec}s</div>
              </div>
            ))}
          </div>
        </div>
      )}

      {feedback.suggestions.length > 0 && (
        <div>
          <div style={{ fontWeight: 600, fontSize: "0.8125rem", marginBottom: "0.5rem" }}>Routing Suggestions</div>
          {feedback.suggestions.map((s, i) => (
            <SuggestionCard key={i} suggestion={s} />
          ))}
        </div>
      )}

      {feedback.suggestions.length === 0 && (
        <div style={{ fontSize: "0.75rem", color: "var(--md-sys-color-on-surface-variant)" }}>
          No routing improvements suggested. Current routing is optimal.
        </div>
      )}
    </div>
  );
}
