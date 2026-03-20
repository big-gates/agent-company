import { useQuery, useMutation, useQueryClient } from "@tanstack/react-query";
import {
  listSuggestions,
  acceptSuggestion,
  dismissSuggestion,
} from "@/shared/api/project-api";
import { projectQueryKeys } from "@/shared/api/project-query-keys";
import type {
  Suggestion,
  SuggestionPriority,
  SuggestionSource,
} from "@/shared/types/project-types";

interface SuggestionInboxProps {
  projectId: string;
}

const priorityColor: Record<SuggestionPriority, string> = {
  critical: "#ef4444",
  high: "#f97316",
  medium: "#eab308",
  low: "#6b7280",
};

const priorityLabel: Record<SuggestionPriority, string> = {
  critical: "Critical",
  high: "High",
  medium: "Medium",
  low: "Low",
};

const sourceLabel: Record<SuggestionSource, string> = {
  anomaly_detection: "Anomaly",
  performance_analysis: "Performance",
  learning_insight: "Learning",
  stale_task: "Stale Task",
  health_check: "Health",
  patrol_scan: "Patrol",
};

const PRIORITY_ORDER: SuggestionPriority[] = ["critical", "high", "medium", "low"];

export function SuggestionInbox({ projectId }: SuggestionInboxProps) {
  const queryClient = useQueryClient();

  const suggestionsQuery = useQuery({
    queryKey: projectQueryKeys.suggestions.all(projectId),
    queryFn: () => listSuggestions(projectId),
    refetchInterval: 30_000,
  });

  const acceptMutation = useMutation({
    mutationFn: (suggestionId: string) =>
      acceptSuggestion(projectId, suggestionId),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: projectQueryKeys.suggestions.all(projectId),
      });
    },
  });

  const dismissMutation = useMutation({
    mutationFn: (suggestionId: string) =>
      dismissSuggestion(projectId, suggestionId),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: projectQueryKeys.suggestions.all(projectId),
      });
    },
  });

  const suggestions = suggestionsQuery.data ?? [];

  // Group by priority
  const grouped: Record<SuggestionPriority, Suggestion[]> = {
    critical: [],
    high: [],
    medium: [],
    low: [],
  };
  for (const s of suggestions) {
    grouped[s.priority]?.push(s);
  }

  const totalCount = suggestions.length;

  return (
    <section
      style={{
        padding: "16px",
        borderRadius: "12px",
        background: "rgba(255,255,255,0.03)",
        border: "1px solid rgba(255,255,255,0.08)",
      }}
    >
      <div
        style={{
          display: "flex",
          alignItems: "center",
          justifyContent: "space-between",
          marginBottom: "12px",
        }}
      >
        <h3
          style={{
            margin: 0,
            fontSize: "1rem",
            fontWeight: 600,
            color: "var(--md-sys-color-on-surface, #e6e0e9)",
          }}
        >
          Suggestion Inbox
          {totalCount > 0 && (
            <span
              style={{
                marginLeft: "8px",
                padding: "2px 8px",
                borderRadius: "12px",
                fontSize: "0.75rem",
                background: "rgba(239,68,68,0.15)",
                color: "#ef4444",
              }}
            >
              {totalCount}
            </span>
          )}
        </h3>
      </div>

      {suggestionsQuery.isLoading && (
        <p style={{ color: "#9ca3af", fontSize: "0.85rem" }}>Loading...</p>
      )}

      {!suggestionsQuery.isLoading && totalCount === 0 && (
        <p style={{ color: "#6b7280", fontSize: "0.85rem", margin: 0 }}>
          No pending suggestions
        </p>
      )}

      {PRIORITY_ORDER.map((priority) => {
        const items = grouped[priority];
        if (items.length === 0) return null;
        return (
          <div key={priority} style={{ marginBottom: "12px" }}>
            <div
              style={{
                display: "flex",
                alignItems: "center",
                gap: "6px",
                marginBottom: "8px",
              }}
            >
              <span
                style={{
                  width: "8px",
                  height: "8px",
                  borderRadius: "50%",
                  background: priorityColor[priority],
                  display: "inline-block",
                }}
              />
              <span
                style={{
                  fontSize: "0.75rem",
                  fontWeight: 600,
                  color: priorityColor[priority],
                  textTransform: "uppercase",
                  letterSpacing: "0.05em",
                }}
              >
                {priorityLabel[priority]} ({items.length})
              </span>
            </div>
            {items.map((suggestion) => (
              <SuggestionCard
                key={suggestion.id}
                suggestion={suggestion}
                onAccept={() => acceptMutation.mutate(suggestion.id)}
                onDismiss={() => dismissMutation.mutate(suggestion.id)}
                isActing={
                  acceptMutation.isPending || dismissMutation.isPending
                }
              />
            ))}
          </div>
        );
      })}
    </section>
  );
}

interface SuggestionCardProps {
  suggestion: Suggestion;
  onAccept: () => void;
  onDismiss: () => void;
  isActing: boolean;
}

function SuggestionCard({
  suggestion,
  onAccept,
  onDismiss,
  isActing,
}: SuggestionCardProps) {
  return (
    <div
      style={{
        padding: "10px 12px",
        marginBottom: "6px",
        borderRadius: "8px",
        background: "rgba(255,255,255,0.04)",
        border: `1px solid ${priorityColor[suggestion.priority]}22`,
      }}
    >
      <div
        style={{
          display: "flex",
          alignItems: "center",
          gap: "8px",
          marginBottom: "4px",
        }}
      >
        <span
          style={{
            padding: "1px 6px",
            borderRadius: "4px",
            fontSize: "0.65rem",
            fontWeight: 600,
            background: "rgba(255,255,255,0.08)",
            color: "#9ca3af",
          }}
        >
          {sourceLabel[suggestion.source] ?? suggestion.source}
        </span>
        <span
          style={{
            fontSize: "0.85rem",
            fontWeight: 500,
            color: "var(--md-sys-color-on-surface, #e6e0e9)",
            flex: 1,
          }}
        >
          {suggestion.title}
        </span>
      </div>
      <p
        style={{
          margin: "0 0 8px",
          fontSize: "0.8rem",
          color: "#9ca3af",
          lineHeight: 1.4,
        }}
      >
        {suggestion.description}
      </p>
      <div style={{ display: "flex", gap: "6px", justifyContent: "flex-end" }}>
        <button
          onClick={onDismiss}
          disabled={isActing}
          style={{
            padding: "4px 10px",
            borderRadius: "6px",
            border: "1px solid rgba(255,255,255,0.12)",
            background: "transparent",
            color: "#9ca3af",
            fontSize: "0.75rem",
            cursor: isActing ? "not-allowed" : "pointer",
            opacity: isActing ? 0.5 : 1,
          }}
        >
          Dismiss
        </button>
        <button
          onClick={onAccept}
          disabled={isActing}
          style={{
            padding: "4px 10px",
            borderRadius: "6px",
            border: "none",
            background: "#3b82f6",
            color: "#fff",
            fontSize: "0.75rem",
            cursor: isActing ? "not-allowed" : "pointer",
            opacity: isActing ? 0.5 : 1,
          }}
        >
          Accept
        </button>
      </div>
    </div>
  );
}
