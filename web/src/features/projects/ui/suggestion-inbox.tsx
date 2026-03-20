import { useState } from "react";
import { useQuery, useMutation, useQueryClient } from "@tanstack/react-query";
import {
  listSuggestions,
  listSuggestionHistory,
  acceptSuggestion,
  dismissSuggestion,
} from "@/shared/api/project-api";
import { projectQueryKeys } from "@/shared/api/project-query-keys";
import type {
  Suggestion,
  SuggestionPriority,
  SuggestionSource,
  SuggestionStatus,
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

const statusLabel: Record<SuggestionStatus, string> = {
  pending: "Pending",
  accepted: "Accepted",
  dismissed: "Dismissed",
  expired: "Expired",
  auto_executed: "Auto",
};

const statusColor: Record<SuggestionStatus, string> = {
  pending: "#eab308",
  accepted: "#22c55e",
  dismissed: "#6b7280",
  expired: "#9ca3af",
  auto_executed: "#8b5cf6",
};

const PRIORITY_ORDER: SuggestionPriority[] = ["critical", "high", "medium", "low"];

type TabValue = "pending" | "history";

export function SuggestionInbox({ projectId }: SuggestionInboxProps) {
  const queryClient = useQueryClient();
  const [activeTab, setActiveTab] = useState<TabValue>("pending");

  const suggestionsQuery = useQuery({
    queryKey: projectQueryKeys.suggestions.all(projectId),
    queryFn: () => listSuggestions(projectId),
    refetchInterval: 30_000,
  });

  const historyQuery = useQuery({
    queryKey: projectQueryKeys.suggestions.history(projectId),
    queryFn: () => listSuggestionHistory(projectId),
    refetchInterval: 60_000,
    enabled: activeTab === "history",
  });

  const acceptMutation = useMutation({
    mutationFn: (suggestionId: string) =>
      acceptSuggestion(projectId, suggestionId),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: projectQueryKeys.suggestions.all(projectId),
      });
      queryClient.invalidateQueries({
        queryKey: projectQueryKeys.suggestions.history(projectId),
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
      queryClient.invalidateQueries({
        queryKey: projectQueryKeys.suggestions.history(projectId),
      });
    },
  });

  const suggestions = suggestionsQuery.data ?? [];
  const history = historyQuery.data ?? [];

  // Group pending by priority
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
        <div style={{ display: "flex", gap: "4px" }}>
          <TabButton
            active={activeTab === "pending"}
            onClick={() => setActiveTab("pending")}
          >
            Pending
          </TabButton>
          <TabButton
            active={activeTab === "history"}
            onClick={() => setActiveTab("history")}
          >
            History
          </TabButton>
        </div>
      </div>

      {activeTab === "pending" && (
        <>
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
                    showActions
                  />
                ))}
              </div>
            );
          })}
        </>
      )}

      {activeTab === "history" && (
        <>
          {historyQuery.isLoading && (
            <p style={{ color: "#9ca3af", fontSize: "0.85rem" }}>Loading...</p>
          )}

          {!historyQuery.isLoading && history.length === 0 && (
            <p style={{ color: "#6b7280", fontSize: "0.85rem", margin: 0 }}>
              No suggestion history
            </p>
          )}

          {history.map((suggestion) => (
            <SuggestionCard
              key={suggestion.id}
              suggestion={suggestion}
              showActions={false}
            />
          ))}
        </>
      )}
    </section>
  );
}

interface TabButtonProps {
  active: boolean;
  onClick: () => void;
  children: React.ReactNode;
}

function TabButton({ active, onClick, children }: TabButtonProps) {
  return (
    <button
      onClick={onClick}
      style={{
        padding: "4px 10px",
        borderRadius: "6px",
        border: "1px solid rgba(255,255,255,0.12)",
        background: active ? "rgba(255,255,255,0.1)" : "transparent",
        color: active
          ? "var(--md-sys-color-on-surface, #e6e0e9)"
          : "#6b7280",
        fontSize: "0.75rem",
        cursor: "pointer",
        fontWeight: active ? 600 : 400,
      }}
    >
      {children}
    </button>
  );
}

interface SuggestionCardProps {
  suggestion: Suggestion;
  onAccept?: () => void;
  onDismiss?: () => void;
  isActing?: boolean;
  showActions: boolean;
}

function SuggestionCard({
  suggestion,
  onAccept,
  onDismiss,
  isActing,
  showActions,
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
        {suggestion.auto_executed && (
          <span
            style={{
              padding: "1px 6px",
              borderRadius: "4px",
              fontSize: "0.65rem",
              fontWeight: 600,
              background: "rgba(139,92,246,0.15)",
              color: "#8b5cf6",
            }}
          >
            Auto
          </span>
        )}
        {!showActions && (
          <span
            style={{
              padding: "1px 6px",
              borderRadius: "4px",
              fontSize: "0.65rem",
              fontWeight: 600,
              background: `${statusColor[suggestion.status]}22`,
              color: statusColor[suggestion.status],
            }}
          >
            {statusLabel[suggestion.status]}
          </span>
        )}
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

      {suggestion.execution_result && (
        <ExecutionResultBadge raw={suggestion.execution_result} />
      )}

      {showActions && (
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
      )}
    </div>
  );
}

interface ParsedResult {
  label: string;
  detail: string;
  color: string;
}

function parseExecutionResult(raw: string): ParsedResult {
  if (raw.startsWith("task_created:")) {
    return {
      label: "Task Created",
      detail: raw.slice("task_created:".length),
      color: "#22c55e",
    };
  }
  if (raw.startsWith("investigation_task_created:")) {
    return {
      label: "Investigation Started",
      detail: raw.slice("investigation_task_created:".length),
      color: "#22c55e",
    };
  }
  if (raw.startsWith("patrol_completed:")) {
    const params = raw.slice("patrol_completed:".length);
    const parts: Record<string, string> = {};
    for (const segment of params.split(":")) {
      const [k, v] = segment.split("=");
      if (k && v) parts[k] = v;
    }
    const suggestions = parts["suggestions"] ?? "0";
    const proposals = parts["proposals_created"] ?? "0";
    return {
      label: "Patrol Completed",
      detail: `${suggestions} findings, ${proposals} proposals`,
      color: "#22c55e",
    };
  }
  if (raw.startsWith("patrol_skipped:")) {
    return {
      label: "Patrol Skipped",
      detail: raw.slice("patrol_skipped:".length).replace(/_/g, " "),
      color: "#eab308",
    };
  }
  if (raw.startsWith("routing_change_logged")) {
    return {
      label: "Routing Change",
      detail: "Manual review required",
      color: "#3b82f6",
    };
  }
  if (raw === "config_review_advisory_logged") {
    return {
      label: "Config Review",
      detail: "Advisory logged",
      color: "#3b82f6",
    };
  }
  if (raw.startsWith("execution_failed")) {
    return {
      label: "Failed",
      detail: raw.slice("execution_failed:".length).trim(),
      color: "#ef4444",
    };
  }
  return { label: "Result", detail: raw, color: "#9ca3af" };
}

function ExecutionResultBadge({ raw }: { raw: string }) {
  const { label, detail, color } = parseExecutionResult(raw);
  return (
    <div
      style={{
        display: "flex",
        alignItems: "center",
        gap: "6px",
        margin: "0 0 8px",
        fontSize: "0.75rem",
        padding: "4px 8px",
        borderRadius: "4px",
        background: `${color}14`,
      }}
    >
      <span
        style={{
          padding: "1px 6px",
          borderRadius: "4px",
          fontWeight: 600,
          fontSize: "0.65rem",
          background: `${color}22`,
          color,
          whiteSpace: "nowrap",
        }}
      >
        {label}
      </span>
      <span style={{ color: "#9ca3af", fontFamily: "monospace" }}>
        {detail}
      </span>
    </div>
  );
}
