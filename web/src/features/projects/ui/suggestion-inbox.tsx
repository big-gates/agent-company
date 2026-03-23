import { useState } from "react";
import { useQuery, useMutation, useQueryClient } from "@tanstack/react-query";
import {
  listSuggestions,
  listSuggestionHistory,
  acceptSuggestion,
  dismissSuggestion,
  fetchSuggestionStats,
  fetchSuggestionImpacts,
} from "@/shared/api/project-api";
import { projectQueryKeys } from "@/shared/api/project-query-keys";
import type {
  Suggestion,
  SuggestionPriority,
  SuggestionSource,
  SuggestionStatus,
  SuggestionImpact,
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
const ALL_SOURCES: SuggestionSource[] = [
  "anomaly_detection",
  "performance_analysis",
  "learning_insight",
  "stale_task",
  "health_check",
  "patrol_scan",
];

type TabValue = "pending" | "history";
type SortMode = "default" | "confidence";

function applyFilters(
  items: Suggestion[],
  filterSource: string,
  filterPriority: string,
): Suggestion[] {
  let result = items;
  if (filterSource !== "all") {
    result = result.filter((s) => s.source === filterSource);
  }
  if (filterPriority !== "all") {
    result = result.filter((s) => s.priority === filterPriority);
  }
  return result;
}

function sortByConfidence(items: Suggestion[]): Suggestion[] {
  return [...items].sort((a, b) => (b.confidence ?? 0) - (a.confidence ?? 0));
}

function ConfidenceBadge({ value }: { value: number }) {
  const pct = Math.round(value * 100);
  const color = pct >= 70 ? "#22c55e" : pct >= 40 ? "#eab308" : "#ef4444";
  return (
    <span
      style={{
        padding: "1px 6px",
        borderRadius: "4px",
        fontSize: "0.65rem",
        fontWeight: 600,
        background: `${color}22`,
        color,
        whiteSpace: "nowrap",
      }}
    >
      {pct}%
    </span>
  );
}

function ImpactBadge({ impact }: { impact: SuggestionImpact }) {
  const pct = Math.round(impact.improvement_pct);
  const color = pct > 0 ? "#22c55e" : "#6b7280";
  return (
    <span
      style={{
        padding: "1px 6px",
        borderRadius: "4px",
        fontSize: "0.65rem",
        fontWeight: 600,
        background: `${color}22`,
        color,
        whiteSpace: "nowrap",
      }}
    >
      Impact: {pct > 0 ? "+" : ""}{pct}%
    </span>
  );
}

export function SuggestionInbox({ projectId }: SuggestionInboxProps) {
  const queryClient = useQueryClient();
  const [activeTab, setActiveTab] = useState<TabValue>("pending");
  const [filterSource, setFilterSource] = useState("all");
  const [filterPriority, setFilterPriority] = useState("all");
  const [sortMode, setSortMode] = useState<SortMode>("default");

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

  const statsQuery = useQuery({
    queryKey: projectQueryKeys.suggestions.stats(projectId),
    queryFn: () => fetchSuggestionStats(projectId),
    refetchInterval: 60_000,
  });

  const impactsQuery = useQuery({
    queryKey: projectQueryKeys.suggestions.impacts(projectId),
    queryFn: () => fetchSuggestionImpacts(projectId),
    refetchInterval: 60_000,
    enabled: activeTab === "history",
  });

  const invalidateSuggestions = () => {
    queryClient.invalidateQueries({
      queryKey: projectQueryKeys.suggestions.all(projectId),
    });
    queryClient.invalidateQueries({
      queryKey: projectQueryKeys.suggestions.history(projectId),
    });
    queryClient.invalidateQueries({
      queryKey: projectQueryKeys.suggestions.stats(projectId),
    });
  };

  const acceptMutation = useMutation({
    mutationFn: (suggestionId: string) =>
      acceptSuggestion(projectId, suggestionId),
    onSuccess: invalidateSuggestions,
  });

  const dismissMutation = useMutation({
    mutationFn: ({ id, reason }: { id: string; reason?: string }) =>
      dismissSuggestion(projectId, id, reason),
    onSuccess: invalidateSuggestions,
  });

  const rawSuggestions = suggestionsQuery.data ?? [];
  const rawHistory = historyQuery.data ?? [];
  const filteredSuggestions = applyFilters(rawSuggestions, filterSource, filterPriority);
  const suggestions =
    sortMode === "confidence"
      ? sortByConfidence(filteredSuggestions)
      : filteredSuggestions;
  const history = applyFilters(rawHistory, filterSource, filterPriority);
  const stats = statsQuery.data;
  const impacts = impactsQuery.data ?? [];

  // Build impact lookup for history tab
  const impactMap = new Map<string, SuggestionImpact>();
  for (const imp of impacts) {
    impactMap.set(imp.suggestion_id, imp);
  }

  // Group pending by priority (only in default sort)
  const grouped: Record<SuggestionPriority, Suggestion[]> = {
    critical: [],
    high: [],
    medium: [],
    low: [],
  };
  if (sortMode === "default") {
    for (const s of suggestions) {
      grouped[s.priority]?.push(s);
    }
  }

  const totalCount = rawSuggestions.length;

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

      {/* Stats bar */}
      {stats && (
        <div
          style={{
            display: "flex",
            gap: "12px",
            marginBottom: "12px",
            padding: "8px 10px",
            borderRadius: "8px",
            background: "rgba(255,255,255,0.04)",
            fontSize: "0.75rem",
            color: "#9ca3af",
            flexWrap: "wrap",
          }}
        >
          <span>
            Accept: <strong style={{ color: "#22c55e" }}>{(stats.acceptance_rate * 100).toFixed(0)}%</strong>
          </span>
          <span>
            Auto-exec: <strong style={{ color: "#8b5cf6" }}>{(stats.auto_execution_rate * 100).toFixed(0)}%</strong>
          </span>
          <span>
            Confidence: <strong style={{ color: "#3b82f6" }}>{(stats.avg_confidence * 100).toFixed(0)}%</strong>
          </span>
          {stats.impact_measured_count > 0 && (
            <span>
              Avg Impact: <strong style={{ color: "#22c55e" }}>+{stats.avg_improvement_pct.toFixed(0)}%</strong>
              <span style={{ marginLeft: "2px", fontSize: "0.65rem" }}>({stats.impact_measured_count})</span>
            </span>
          )}
          <span>
            Pending: <strong style={{ color: "#eab308" }}>{stats.pending}</strong>
          </span>
          <span>
            Total: <strong>{stats.total}</strong>
          </span>
        </div>
      )}

      {/* Filters */}
      <div
        style={{
          display: "flex",
          gap: "8px",
          marginBottom: "12px",
          flexWrap: "wrap",
        }}
      >
        <select
          value={filterSource}
          onChange={(e) => setFilterSource(e.target.value)}
          style={filterSelectStyle}
        >
          <option value="all">All Sources</option>
          {ALL_SOURCES.map((src) => (
            <option key={src} value={src}>
              {sourceLabel[src]}
            </option>
          ))}
        </select>
        <select
          value={filterPriority}
          onChange={(e) => setFilterPriority(e.target.value)}
          style={filterSelectStyle}
        >
          <option value="all">All Priorities</option>
          {PRIORITY_ORDER.map((p) => (
            <option key={p} value={p}>
              {priorityLabel[p]}
            </option>
          ))}
        </select>
        {activeTab === "pending" && (
          <select
            value={sortMode}
            onChange={(e) => setSortMode(e.target.value as SortMode)}
            style={filterSelectStyle}
          >
            <option value="default">Sort: Priority</option>
            <option value="confidence">Sort: Confidence</option>
          </select>
        )}
      </div>

      {activeTab === "pending" && (
        <>
          {suggestionsQuery.isLoading && (
            <p style={{ color: "#9ca3af", fontSize: "0.85rem" }}>Loading...</p>
          )}

          {!suggestionsQuery.isLoading && suggestions.length === 0 && (
            <p style={{ color: "#6b7280", fontSize: "0.85rem", margin: 0 }}>
              No pending suggestions
            </p>
          )}

          {sortMode === "confidence" ? (
            suggestions.map((suggestion) => (
              <SuggestionCard
                key={suggestion.id}
                suggestion={suggestion}
                onAccept={() => acceptMutation.mutate(suggestion.id)}
                onDismiss={(reason) =>
                  dismissMutation.mutate({ id: suggestion.id, reason })
                }
                isActing={
                  acceptMutation.isPending || dismissMutation.isPending
                }
                showActions
              />
            ))
          ) : (
            PRIORITY_ORDER.map((priority) => {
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
                      onDismiss={(reason) =>
                        dismissMutation.mutate({ id: suggestion.id, reason })
                      }
                      isActing={
                        acceptMutation.isPending || dismissMutation.isPending
                      }
                      showActions
                    />
                  ))}
                </div>
              );
            })
          )}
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
              impact={impactMap.get(suggestion.id)}
            />
          ))}
        </>
      )}
    </section>
  );
}

const filterSelectStyle: React.CSSProperties = {
  padding: "4px 8px",
  borderRadius: "6px",
  border: "1px solid rgba(255,255,255,0.12)",
  background: "rgba(255,255,255,0.06)",
  color: "var(--md-sys-color-on-surface, #e6e0e9)",
  fontSize: "0.75rem",
  cursor: "pointer",
};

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
  onDismiss?: (reason?: string) => void;
  isActing?: boolean;
  showActions: boolean;
  impact?: SuggestionImpact;
}

function SuggestionCard({
  suggestion,
  onAccept,
  onDismiss,
  isActing,
  showActions,
  impact,
}: SuggestionCardProps) {
  const [showDismissInput, setShowDismissInput] = useState(false);
  const [dismissReason, setDismissReason] = useState("");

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
          flexWrap: "wrap",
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
        {suggestion.confidence != null && (
          <ConfidenceBadge value={suggestion.confidence} />
        )}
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
        {impact && <ImpactBadge impact={impact} />}
        {suggestion.department_id && (
          <span
            style={{
              padding: "1px 6px",
              borderRadius: "4px",
              fontSize: "0.6rem",
              background: "rgba(255,255,255,0.06)",
              color: "#6b7280",
            }}
          >
            dept:{suggestion.department_id.slice(0, 8)}
          </span>
        )}
        {suggestion.agent_id && (
          <span
            style={{
              padding: "1px 6px",
              borderRadius: "4px",
              fontSize: "0.6rem",
              background: "rgba(255,255,255,0.06)",
              color: "#6b7280",
            }}
          >
            agent:{suggestion.agent_id.slice(0, 8)}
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

      {suggestion.dismiss_reason && (
        <div
          style={{
            fontSize: "0.75rem",
            color: "#6b7280",
            marginBottom: "8px",
            fontStyle: "italic",
          }}
        >
          Dismiss reason: {suggestion.dismiss_reason}
        </div>
      )}

      {showActions && (
        <>
          {showDismissInput && (
            <div
              style={{
                display: "flex",
                gap: "4px",
                marginBottom: "6px",
                alignItems: "center",
              }}
            >
              <input
                type="text"
                placeholder="Reason (optional)"
                value={dismissReason}
                onChange={(e) => setDismissReason(e.target.value)}
                style={{
                  flex: 1,
                  padding: "4px 8px",
                  borderRadius: "6px",
                  border: "1px solid rgba(255,255,255,0.12)",
                  background: "rgba(255,255,255,0.06)",
                  color: "var(--md-sys-color-on-surface, #e6e0e9)",
                  fontSize: "0.75rem",
                }}
              />
              <button
                onClick={() => {
                  onDismiss?.(dismissReason || undefined);
                  setShowDismissInput(false);
                  setDismissReason("");
                }}
                disabled={isActing}
                style={{
                  padding: "4px 10px",
                  borderRadius: "6px",
                  border: "none",
                  background: "#6b7280",
                  color: "#fff",
                  fontSize: "0.75rem",
                  cursor: isActing ? "not-allowed" : "pointer",
                }}
              >
                Confirm
              </button>
              <button
                onClick={() => {
                  setShowDismissInput(false);
                  setDismissReason("");
                }}
                style={{
                  padding: "4px 8px",
                  borderRadius: "6px",
                  border: "1px solid rgba(255,255,255,0.12)",
                  background: "transparent",
                  color: "#9ca3af",
                  fontSize: "0.75rem",
                  cursor: "pointer",
                }}
              >
                Cancel
              </button>
            </div>
          )}
          <div style={{ display: "flex", gap: "6px", justifyContent: "flex-end" }}>
            {!showDismissInput && (
              <button
                onClick={() => setShowDismissInput(true)}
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
            )}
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
        </>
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
  if (raw.startsWith("config_review_task_created:")) {
    return {
      label: "Review Task Created",
      detail: raw.slice("config_review_task_created:".length),
      color: "#22c55e",
    };
  }
  if (raw.startsWith("routing_changed:")) {
    const params = raw.slice("routing_changed:".length);
    const parts: Record<string, string> = {};
    for (const segment of params.split(":")) {
      const [k, v] = segment.split("=");
      if (k && v) parts[k] = v;
    }
    return {
      label: "Routing Changed",
      detail: `${parts["category"] ?? "?"}: ${parts["old"] ?? "?"} → ${parts["new"] ?? "?"}`,
      color: "#3b82f6",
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
