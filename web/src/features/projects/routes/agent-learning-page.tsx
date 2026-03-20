import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useParams, Link } from "react-router-dom";
import { useState } from "react";

import {
  getDashboardSummary,
  getEpisodes,
  getAgentMemory,
  getLearningInsights,
  getLearningStats,
  submitEpisodeFeedback,
} from "@/shared/api/project-api";
import { projectQueryKeys } from "@/shared/api/project-query-keys";
import type {
  AgentMemory,
  DepartmentOverview,
  Episode,
  EpisodeOutcome,
  LearningInsight,
  LearningStats,
  TrajectoryEvent,
} from "@/shared/types/project-types";
import { PageShell } from "@/shared/ui/components/page-shell";
import { usePageTitle } from "@/shared/ui/hooks/use-page-title";
import { LearningTrendChart } from "../ui/learning-trend-chart";

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

const INSIGHT_ICONS: Record<LearningInsight["insight_type"], string> = {
  failure_pattern: "\u26a0",
  success_pattern: "\u2713",
  file_hotspot: "\ud83d\udcdd",
  duration_anomaly: "\u23f1",
  cross_department_correlation: "\ud83d\udd17",
};

const INSIGHT_COLORS: Record<LearningInsight["insight_type"], string> = {
  failure_pattern: "#f44336",
  success_pattern: "#4caf50",
  file_hotspot: "#ff9800",
  duration_anomaly: "#2196f3",
  cross_department_correlation: "#9c27b0",
};

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

function outcomeStatus(outcome: EpisodeOutcome): "success" | "failed" {
  return outcome.status;
}

function formatDuration(sec: number): string {
  if (sec < 60) return `${String(sec)}s`;
  const m = Math.floor(sec / 60);
  const s = sec % 60;
  return s > 0 ? `${String(m)}m ${String(s)}s` : `${String(m)}m`;
}

function formatTime(iso: string): string {
  try {
    const d = new Date(iso);
    return d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" });
  } catch {
    return iso;
  }
}

// ---------------------------------------------------------------------------
// Trajectory Event Icons
// ---------------------------------------------------------------------------

const TRAJECTORY_ICONS: Record<TrajectoryEvent["event_type"], string> = {
  file_read: "\ud83d\udcc4",
  file_write: "\u270f",
  command_execute: "\u25b6",
  thinking: "\ud83d\udca1",
  question: "\u2753",
  response: "\ud83d\udcac",
};

const TRAJECTORY_LABELS: Record<TrajectoryEvent["event_type"], string> = {
  file_read: "File Read",
  file_write: "File Write",
  command_execute: "Command",
  thinking: "Thinking",
  question: "Question",
  response: "Response",
};

// ---------------------------------------------------------------------------
// Episode Detail Panel
// ---------------------------------------------------------------------------

function EpisodeDetailPanel({
  episode,
  onClose,
  projectId,
  deptId,
}: {
  episode: Episode;
  onClose: () => void;
  projectId: string;
  deptId: string;
}) {
  const [feedback, setFeedback] = useState<"good" | "bad" | null>(
    episode.patch_accepted === true ? "good" : episode.patch_accepted === false ? "bad" : null,
  );
  const [rejectReason, setRejectReason] = useState("");
  const queryClient = useQueryClient();
  const feedbackMutation = useMutation({
    mutationFn: ({ accepted, reason }: { accepted: boolean; reason?: string }) =>
      submitEpisodeFeedback(projectId, deptId, episode.id, accepted, reason),
    onSuccess: () => {
      queryClient.invalidateQueries({
        queryKey: projectQueryKeys.learning.episodes(projectId, deptId),
      });
    },
  });
  const outcome = episode.outcome;
  const summary = outcome.status === "success" ? outcome.summary : outcome.reason;
  const trajectory = episode.trajectory ?? [];

  return (
    <div
      style={{
        position: "fixed",
        inset: 0,
        background: "rgba(0,0,0,0.6)",
        display: "flex",
        justifyContent: "center",
        alignItems: "center",
        zIndex: 1000,
      }}
      onClick={(e) => { if (e.target === e.currentTarget) onClose(); }}
    >
      <div
        style={{
          background: "var(--ac-ref-color-slate900, #0f172a)",
          border: "1px solid var(--ac-ref-color-slate700, #334155)",
          borderRadius: "12px",
          padding: "24px",
          maxWidth: "640px",
          width: "90vw",
          maxHeight: "80vh",
          overflow: "auto",
          color: "#e2e8f0",
        }}
      >
        {/* Header */}
        <div style={{ display: "flex", justifyContent: "space-between", alignItems: "flex-start", marginBottom: "16px" }}>
          <div>
            <h3 style={{ margin: 0, fontSize: "16px" }}>{episode.task_title}</h3>
            <span style={{ fontSize: "12px", color: "#94a3b8" }}>
              {formatTime(episode.created_at)} &middot; {formatDuration(episode.duration_sec)}
            </span>
          </div>
          <button
            type="button"
            onClick={onClose}
            style={{ background: "none", border: "none", color: "#94a3b8", cursor: "pointer", fontSize: "18px", padding: "4px" }}
          >
            &times;
          </button>
        </div>

        {/* Result summary */}
        <div style={{
          padding: "10px 12px",
          borderRadius: "8px",
          background: outcome.status === "success" ? "rgba(76,175,80,0.1)" : "rgba(244,67,54,0.1)",
          border: `1px solid ${outcome.status === "success" ? "rgba(76,175,80,0.3)" : "rgba(244,67,54,0.3)"}`,
          marginBottom: "16px",
          fontSize: "13px",
        }}>
          <strong style={{ color: outcome.status === "success" ? "#4caf50" : "#f44336" }}>
            {outcome.status === "success" ? "Success" : "Failed"}
          </strong>
          <div style={{ marginTop: "4px", color: "#cbd5e1" }}>{summary}</div>
        </div>

        {/* Trajectory timeline */}
        {trajectory.length > 0 ? (
          <div style={{ marginBottom: "16px" }}>
            <h4 style={{ margin: "0 0 8px 0", fontSize: "13px", color: "#94a3b8" }}>
              Trajectory ({String(trajectory.length)} events)
            </h4>
            <div style={{ display: "flex", flexDirection: "column", gap: "4px", maxHeight: "200px", overflow: "auto" }}>
              {trajectory.map((evt, i) => (
                <div
                  key={`${evt.event_type}-${i}`}
                  style={{
                    display: "flex",
                    gap: "8px",
                    alignItems: "flex-start",
                    padding: "6px 8px",
                    borderRadius: "6px",
                    background: "rgba(255,255,255,0.03)",
                    fontSize: "12px",
                  }}
                >
                  <span style={{ flexShrink: 0, width: "20px", textAlign: "center" }}>
                    {TRAJECTORY_ICONS[evt.event_type]}
                  </span>
                  <div style={{ flex: 1, minWidth: 0 }}>
                    <span style={{ color: "#818cf8", fontWeight: 600, marginRight: "6px" }}>
                      {TRAJECTORY_LABELS[evt.event_type]}
                    </span>
                    <span style={{ color: "#cbd5e1" }}>{evt.detail}</span>
                  </div>
                  <span style={{ flexShrink: 0, color: "#64748b", fontSize: "10px" }}>
                    {formatTime(evt.timestamp)}
                  </span>
                </div>
              ))}
            </div>
          </div>
        ) : null}

        {/* Files changed */}
        {episode.files_changed.length > 0 ? (
          <div style={{ marginBottom: "16px" }}>
            <h4 style={{ margin: "0 0 8px 0", fontSize: "13px", color: "#94a3b8" }}>
              Files Changed ({String(episode.files_changed.length)})
            </h4>
            <div style={{ display: "flex", flexWrap: "wrap", gap: "4px" }}>
              {episode.files_changed.map((f) => (
                <span
                  key={f}
                  style={{
                    fontSize: "11px",
                    padding: "2px 8px",
                    borderRadius: "4px",
                    background: "rgba(129,140,248,0.1)",
                    border: "1px solid rgba(129,140,248,0.2)",
                    color: "#cbd5e1",
                    fontFamily: "monospace",
                  }}
                >
                  {f}
                </span>
              ))}
            </div>
          </div>
        ) : null}

        {/* Insights */}
        {episode.insights.length > 0 ? (
          <div style={{ marginBottom: "16px" }}>
            <h4 style={{ margin: "0 0 8px 0", fontSize: "13px", color: "#94a3b8" }}>Insights</h4>
            <ul style={{ margin: 0, paddingLeft: "18px", fontSize: "12px", color: "#cbd5e1" }}>
              {episode.insights.map((ins, i) => (
                <li key={`ins-${i}`}>{ins}</li>
              ))}
            </ul>
          </div>
        ) : null}

        {/* Reviewer decision */}
        {episode.reviewer_decision ? (
          <div style={{ marginBottom: "16px", fontSize: "12px" }}>
            <span style={{ color: "#94a3b8" }}>Reviewer: </span>
            <span style={{
              color: episode.reviewer_decision === "approved" ? "#4caf50"
                : episode.reviewer_decision === "rejected" ? "#f44336" : "#ff9800",
              fontWeight: 600,
            }}>
              {episode.reviewer_decision.replace("_", " ")}
            </span>
          </div>
        ) : null}

        {/* User feedback buttons */}
        <div style={{ borderTop: "1px solid rgba(255,255,255,0.06)", paddingTop: "12px" }}>
          <div style={{ display: "flex", gap: "8px" }}>
            <span style={{ fontSize: "12px", color: "#94a3b8", alignSelf: "center" }}>Was this result helpful?</span>
            <button
              type="button"
              onClick={() => { setFeedback("good"); feedbackMutation.mutate({ accepted: true }); }}
              disabled={feedbackMutation.isPending}
              style={{
                padding: "4px 14px",
                borderRadius: "6px",
                border: `1px solid ${feedback === "good" ? "#4caf50" : "rgba(255,255,255,0.1)"}`,
                background: feedback === "good" ? "rgba(76,175,80,0.15)" : "transparent",
                color: feedback === "good" ? "#4caf50" : "#cbd5e1",
                cursor: feedbackMutation.isPending ? "wait" : "pointer",
                fontSize: "13px",
              }}
            >
              Good
            </button>
            <button
              type="button"
              onClick={() => setFeedback("bad")}
              disabled={feedbackMutation.isPending}
              style={{
                padding: "4px 14px",
                borderRadius: "6px",
                border: `1px solid ${feedback === "bad" ? "#f44336" : "rgba(255,255,255,0.1)"}`,
                background: feedback === "bad" ? "rgba(244,67,54,0.15)" : "transparent",
                color: feedback === "bad" ? "#f44336" : "#cbd5e1",
                cursor: feedbackMutation.isPending ? "wait" : "pointer",
                fontSize: "13px",
              }}
            >
              Bad
            </button>
          </div>
          {feedback === "bad" && (
            <div style={{ marginTop: "8px" }}>
              <textarea
                placeholder="Why was this rejected? (optional)"
                value={rejectReason}
                onChange={(e) => setRejectReason(e.target.value)}
                style={{
                  width: "100%",
                  minHeight: "60px",
                  padding: "8px",
                  borderRadius: "6px",
                  border: "1px solid var(--ac-ref-color-slate600, #475569)",
                  background: "var(--ac-ref-color-slate800, #1e293b)",
                  color: "#e2e8f0",
                  resize: "vertical",
                  boxSizing: "border-box",
                  fontSize: "13px",
                }}
              />
              <button
                type="button"
                onClick={() => {
                  feedbackMutation.mutate({
                    accepted: false,
                    reason: rejectReason.trim() || undefined,
                  });
                }}
                disabled={feedbackMutation.isPending}
                style={{
                  marginTop: "4px",
                  padding: "4px 14px",
                  borderRadius: "6px",
                  border: "1px solid #f44336",
                  background: "rgba(244,67,54,0.15)",
                  color: "#f44336",
                  cursor: feedbackMutation.isPending ? "wait" : "pointer",
                  fontSize: "13px",
                }}
              >
                Submit Rejection
              </button>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------------
// Episode Browser
// ---------------------------------------------------------------------------

function EpisodeBrowser({
  episodes,
  isLoading,
  departments,
  projectId,
}: {
  episodes: Episode[];
  isLoading: boolean;
  departments: DepartmentOverview[];
  projectId: string;
}) {
  const [selectedEpisode, setSelectedEpisode] = useState<Episode | null>(null);
  const deptMap = new Map(departments.map((d) => [d.id, d.name]));

  if (isLoading) {
    return <p style={{ color: "#999", fontSize: "13px" }}>Loading episodes...</p>;
  }

  if (episodes.length === 0) {
    return (
      <p style={{ color: "#999", fontSize: "13px" }}>
        No episodes yet. Complete tasks to generate learning data.
      </p>
    );
  }

  const sorted = [...episodes].sort(
    (a, b) => new Date(b.created_at).getTime() - new Date(a.created_at).getTime(),
  );

  return (
    <div style={{ overflowX: "auto" }}>
      <table className="episode-table">
        <thead>
          <tr>
            <th>Time</th>
            <th>Department</th>
            <th>Task</th>
            <th>Outcome</th>
            <th>Duration</th>
          </tr>
        </thead>
        <tbody>
          {sorted.map((ep) => {
            const status = outcomeStatus(ep.outcome);
            return (
              <tr
                key={ep.id}
                onClick={() => setSelectedEpisode(ep)}
                style={{ cursor: "pointer" }}
              >
                <td>{formatTime(ep.created_at)}</td>
                <td>{deptMap.get(ep.department_id) ?? ep.department_id.slice(0, 8)}</td>
                <td>{ep.task_title}</td>
                <td>
                  <span style={{
                    color: status === "success" ? "#4caf50" : "#f44336",
                    fontWeight: 600,
                  }}>
                    {status === "success" ? "\u2713" : "\u2717"}
                  </span>
                </td>
                <td>{formatDuration(ep.duration_sec)}</td>
              </tr>
            );
          })}
        </tbody>
      </table>
      {selectedEpisode ? (
        <EpisodeDetailPanel
          episode={selectedEpisode}
          onClose={() => setSelectedEpisode(null)}
          projectId={projectId}
          deptId={selectedEpisode.department_id}
        />
      ) : null}
    </div>
  );
}

// ---------------------------------------------------------------------------
// Agent Memory Viewer
// ---------------------------------------------------------------------------

function AgentMemoryViewer({
  memory,
  stats,
  isLoading,
}: {
  memory: AgentMemory | null;
  stats: LearningStats | null;
  isLoading: boolean;
}) {
  const [showAllFiles, setShowAllFiles] = useState(false);

  if (isLoading) {
    return <p style={{ color: "#999", fontSize: "13px" }}>Loading memory...</p>;
  }

  if (!memory) {
    return (
      <p style={{ color: "#999", fontSize: "13px" }}>
        Select an agent to view memory.
      </p>
    );
  }

  const maxFrequency = Math.max(...memory.conventions.map((c) => c.frequency), 1);
  const successRate = memory.total_completed + memory.total_failed > 0
    ? (memory.total_completed / (memory.total_completed + memory.total_failed)) * 100
    : 0;

  // Group files by directory for tree view
  const fileTree = new Map<string, string[]>();
  for (const f of memory.familiar_files) {
    const parts = f.split("/");
    const dir = parts.length > 1 ? parts.slice(0, -1).join("/") : ".";
    const existing = fileTree.get(dir);
    if (existing) existing.push(parts[parts.length - 1]);
    else fileTree.set(dir, [parts[parts.length - 1]]);
  }

  return (
    <div className="memory-card">
      {/* Stats row */}
      <div className="memory-stats-row">
        <div>
          <strong style={{ color: "#4caf50" }}>{String(memory.total_completed)}</strong>
          <span style={{ color: "#999", marginLeft: "4px", fontSize: "12px" }}>completed</span>
        </div>
        <div>
          <strong style={{ color: "#f44336" }}>{String(memory.total_failed)}</strong>
          <span style={{ color: "#999", marginLeft: "4px", fontSize: "12px" }}>failed</span>
        </div>
        <div>
          <strong style={{ color: successRate >= 70 ? "#4caf50" : successRate >= 50 ? "#ff9800" : "#f44336" }}>
            {successRate.toFixed(0)}%
          </strong>
          <span style={{ color: "#999", marginLeft: "4px", fontSize: "12px" }}>success rate</span>
        </div>
        {stats ? (
          <div>
            <strong>{formatDuration(stats.avg_duration_sec)}</strong>
            <span style={{ color: "#999", marginLeft: "4px", fontSize: "12px" }}>avg duration</span>
          </div>
        ) : null}
      </div>

      {/* Task Summaries Timeline */}
      {memory.task_summaries.length > 0 ? (
        <div style={{ marginTop: "16px" }}>
          <h4 style={{ margin: "0 0 8px 0", fontSize: "13px", color: "#94a3b8" }}>
            Recent Tasks ({String(memory.task_summaries.length)})
          </h4>
          <div style={{ display: "flex", flexDirection: "column", gap: "6px", maxHeight: "180px", overflow: "auto" }}>
            {memory.task_summaries.slice(0, 10).map((ts, i) => {
              const isSuccess = ts.outcome === "success" || ts.outcome === "completed";
              return (
                <div
                  key={`${ts.task_title}-${i}`}
                  style={{
                    display: "flex",
                    gap: "8px",
                    alignItems: "flex-start",
                    padding: "6px 8px",
                    borderRadius: "6px",
                    background: "rgba(255,255,255,0.02)",
                    borderLeft: `3px solid ${isSuccess ? "#4caf50" : "#f44336"}`,
                  }}
                >
                  <span style={{ color: isSuccess ? "#4caf50" : "#f44336", flexShrink: 0 }}>
                    {isSuccess ? "\u2713" : "\u2717"}
                  </span>
                  <div style={{ flex: 1, minWidth: 0 }}>
                    <div style={{ fontSize: "12px", fontWeight: 500, whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis" }}>
                      {ts.task_title}
                    </div>
                    {ts.files_changed.length > 0 ? (
                      <div style={{ fontSize: "10px", color: "#64748b", marginTop: "2px" }}>
                        {String(ts.files_changed.length)} file(s)
                      </div>
                    ) : null}
                  </div>
                  <span style={{ fontSize: "10px", color: "#64748b", flexShrink: 0 }}>
                    {ts.completed_at ? new Date(ts.completed_at).toLocaleDateString() : ""}
                  </span>
                </div>
              );
            })}
          </div>
        </div>
      ) : null}

      {/* Familiar Files Tree */}
      {memory.familiar_files.length > 0 ? (
        <div style={{ marginTop: "16px" }}>
          <h4 style={{ margin: "0 0 8px 0", fontSize: "13px", color: "#94a3b8" }}>
            Familiar Files ({String(memory.familiar_files.length)})
          </h4>
          <div style={{ maxHeight: showAllFiles ? "none" : "150px", overflow: "auto" }}>
            {Array.from(fileTree.entries()).map(([dir, files]) => (
              <div key={dir} style={{ marginBottom: "6px" }}>
                <div style={{ fontSize: "11px", color: "#64748b", fontWeight: 600, marginBottom: "2px" }}>
                  {dir}/
                </div>
                <div style={{ display: "flex", flexWrap: "wrap", gap: "3px", paddingLeft: "12px" }}>
                  {files.map((f) => (
                    <span key={f} className="memory-file-chip">{f}</span>
                  ))}
                </div>
              </div>
            ))}
          </div>
          {memory.familiar_files.length > 15 ? (
            <button
              type="button"
              onClick={() => setShowAllFiles((p) => !p)}
              style={{
                background: "none",
                border: "none",
                color: "#818cf8",
                cursor: "pointer",
                fontSize: "11px",
                marginTop: "4px",
                padding: 0,
              }}
            >
              {showAllFiles ? "Show less" : `Show all ${String(memory.familiar_files.length)} files`}
            </button>
          ) : null}
        </div>
      ) : null}

      {/* Conventions with frequency bars */}
      {memory.conventions.length > 0 ? (
        <div style={{ marginTop: "16px" }}>
          <h4 style={{ margin: "0 0 8px 0", fontSize: "13px", color: "#94a3b8" }}>
            Conventions
          </h4>
          <div style={{ display: "flex", flexDirection: "column", gap: "6px" }}>
            {memory.conventions.slice(0, 8).map((c) => (
              <div key={c.pattern}>
                <div style={{ display: "flex", justifyContent: "space-between", fontSize: "12px", marginBottom: "2px" }}>
                  <span>
                    <code style={{ color: "#818cf8" }}>{c.pattern}</code>
                    <span style={{ color: "#666", marginLeft: "6px" }}>{c.description}</span>
                  </span>
                  <span style={{ color: "#64748b" }}>{String(c.frequency)}x</span>
                </div>
                <div style={{ height: "4px", borderRadius: "2px", background: "rgba(255,255,255,0.06)", overflow: "hidden" }}>
                  <div
                    style={{
                      height: "100%",
                      width: `${(c.frequency / maxFrequency) * 100}%`,
                      borderRadius: "2px",
                      background: "#818cf8",
                    }}
                  />
                </div>
              </div>
            ))}
          </div>
        </div>
      ) : null}

      {/* Preferred Approaches as cards */}
      {memory.preferred_approaches.length > 0 ? (
        <div style={{ marginTop: "16px" }}>
          <h4 style={{ margin: "0 0 8px 0", fontSize: "13px", color: "#94a3b8" }}>
            Preferred Approaches
          </h4>
          <div style={{ display: "flex", flexWrap: "wrap", gap: "6px" }}>
            {memory.preferred_approaches.map((a) => (
              <span
                key={a}
                style={{
                  fontSize: "12px",
                  padding: "4px 10px",
                  borderRadius: "6px",
                  background: "rgba(129,140,248,0.1)",
                  border: "1px solid rgba(129,140,248,0.2)",
                  color: "#cbd5e1",
                }}
              >
                {a}
              </span>
            ))}
          </div>
        </div>
      ) : null}
    </div>
  );
}

// ---------------------------------------------------------------------------
// Insight List
// ---------------------------------------------------------------------------

function InsightList({
  insights,
  isLoading,
}: {
  insights: LearningInsight[];
  isLoading: boolean;
}) {
  if (isLoading) {
    return <p style={{ color: "#999", fontSize: "13px" }}>Loading insights...</p>;
  }

  if (insights.length === 0) {
    return (
      <p style={{ color: "#999", fontSize: "13px" }}>
        No insights yet.
      </p>
    );
  }

  return (
    <div style={{ display: "flex", flexDirection: "column", gap: "8px" }}>
      {insights.map((insight) => (
        <div
          key={insight.id}
          style={{
            display: "flex",
            alignItems: "flex-start",
            gap: "8px",
            padding: "8px",
            borderRadius: "6px",
            background: "rgba(255,255,255,0.03)",
          }}
        >
          <span style={{ color: INSIGHT_COLORS[insight.insight_type], fontSize: "16px" }}>
            {INSIGHT_ICONS[insight.insight_type]}
          </span>
          <div style={{ flex: 1 }}>
            <div style={{ fontSize: "13px", fontWeight: 500 }}>
              {insight.description}
            </div>
            <div style={{ fontSize: "11px", color: "#999", marginTop: "2px" }}>
              {String(insight.evidence_count)} evidence(s)
            </div>
          </div>
        </div>
      ))}
    </div>
  );
}

// ---------------------------------------------------------------------------
// Main Page
// ---------------------------------------------------------------------------

export function AgentLearningPage() {
  const { projectId } = useParams<{ projectId: string }>();
  const safeProjectId = projectId ?? "";

  const [selectedDeptId, setSelectedDeptId] = useState<string>("__all__");
  const [selectedAgentId, setSelectedAgentId] = useState<string>("");
  const [outcomeFilter, setOutcomeFilter] = useState<string>("all");

  usePageTitle("Agent Learning");

  const dashboardQuery = useQuery({
    queryKey: projectQueryKeys.dashboard.summary(safeProjectId),
    queryFn: () => getDashboardSummary(safeProjectId),
    enabled: safeProjectId.length > 0,
  });

  const departments = dashboardQuery.data?.departments ?? [];
  const activeDeptId = selectedDeptId === "__all__" ? null : selectedDeptId;

  // Auto-select first department's first agent
  const activeDept = departments.find((d) => d.id === activeDeptId);
  const agents = activeDept?.agents ?? [];
  const effectiveAgentId = selectedAgentId || (agents.length > 0 ? agents[0].id : "");

  const episodesQuery = useQuery({
    queryKey: projectQueryKeys.learning.episodes(safeProjectId, activeDeptId ?? "__all__"),
    queryFn: async () => {
      if (!activeDeptId) {
        // Fetch episodes from all departments
        const allEpisodes: Episode[] = [];
        for (const dept of departments) {
          try {
            const res = await getEpisodes(safeProjectId, dept.id);
            allEpisodes.push(...res.episodes);
          } catch {
            // skip dept on error
          }
        }
        return allEpisodes;
      }
      const res = await getEpisodes(safeProjectId, activeDeptId);
      return res.episodes;
    },
    enabled: safeProjectId.length > 0 && departments.length > 0,
  });

  const memoryQuery = useQuery({
    queryKey: projectQueryKeys.learning.memory(
      safeProjectId,
      activeDeptId ?? "",
      effectiveAgentId,
    ),
    queryFn: () => getAgentMemory(safeProjectId, activeDeptId!, effectiveAgentId),
    enabled: safeProjectId.length > 0 && !!activeDeptId && effectiveAgentId.length > 0,
  });

  const insightsQuery = useQuery({
    queryKey: projectQueryKeys.learning.insights(safeProjectId),
    queryFn: () => getLearningInsights(safeProjectId),
    enabled: safeProjectId.length > 0,
  });

  const statsQuery = useQuery({
    queryKey: projectQueryKeys.learning.stats(safeProjectId, activeDeptId ?? ""),
    queryFn: () => getLearningStats(safeProjectId, activeDeptId!),
    enabled: safeProjectId.length > 0 && !!activeDeptId,
  });

  // Filter episodes by outcome
  const episodes = (episodesQuery.data ?? []).filter((ep) => {
    if (outcomeFilter === "all") return true;
    return outcomeStatus(ep.outcome) === outcomeFilter;
  });

  const insights = insightsQuery.data?.insights ?? [];

  if (!safeProjectId) {
    return (
      <PageShell title="Agent Learning">
        <p>Invalid project ID.</p>
      </PageShell>
    );
  }

  return (
    <PageShell
      title="Agent Learning"
      actions={
        <Link
          to={`/projects/${encodeURIComponent(safeProjectId)}`}
          className="button secondary"
          style={{ textDecoration: "none" }}
        >
          Back to Project
        </Link>
      }
    >
      <div className="learning-page-layout">
        {/* Learning Trend Chart */}
        <LearningTrendChart
          episodes={episodesQuery.data ?? []}
          insights={insights}
        />

        {/* Filters */}
        <div className="learning-page-filters">
          <div className="form-field" style={{ margin: 0 }}>
            <label htmlFor="dept-filter" style={{ fontSize: "12px", color: "#94a3b8" }}>
              Department
            </label>
            <select
              id="dept-filter"
              value={selectedDeptId}
              onChange={(e) => {
                setSelectedDeptId(e.target.value);
                setSelectedAgentId("");
              }}
              style={{
                background: "var(--ac-ref-color-slate800, #1e293b)",
                color: "inherit",
                border: "1px solid var(--ac-ref-color-slate700, #334155)",
                borderRadius: "6px",
                padding: "6px 10px",
                fontSize: "13px",
              }}
            >
              <option value="__all__">All Departments</option>
              {departments.map((d) => (
                <option key={d.id} value={d.id}>
                  {d.name}
                </option>
              ))}
            </select>
          </div>

          {activeDept && agents.length > 0 ? (
            <div className="form-field" style={{ margin: 0 }}>
              <label htmlFor="agent-filter" style={{ fontSize: "12px", color: "#94a3b8" }}>
                Agent
              </label>
              <select
                id="agent-filter"
                value={effectiveAgentId}
                onChange={(e) => setSelectedAgentId(e.target.value)}
                style={{
                  background: "var(--ac-ref-color-slate800, #1e293b)",
                  color: "inherit",
                  border: "1px solid var(--ac-ref-color-slate700, #334155)",
                  borderRadius: "6px",
                  padding: "6px 10px",
                  fontSize: "13px",
                }}
              >
                {agents.map((a) => (
                  <option key={a.id} value={a.id}>
                    {a.name} ({a.agent_type})
                  </option>
                ))}
              </select>
            </div>
          ) : null}

          <div className="form-field" style={{ margin: 0 }}>
            <label htmlFor="outcome-filter" style={{ fontSize: "12px", color: "#94a3b8" }}>
              Outcome
            </label>
            <select
              id="outcome-filter"
              value={outcomeFilter}
              onChange={(e) => setOutcomeFilter(e.target.value)}
              style={{
                background: "var(--ac-ref-color-slate800, #1e293b)",
                color: "inherit",
                border: "1px solid var(--ac-ref-color-slate700, #334155)",
                borderRadius: "6px",
                padding: "6px 10px",
                fontSize: "13px",
              }}
            >
              <option value="all">All</option>
              <option value="success">Success</option>
              <option value="failed">Failed</option>
            </select>
          </div>
        </div>

        {/* Episode Browser */}
        <section className="section-card">
          <h3 style={{ margin: "0 0 12px 0" }}>
            Episodes ({String(episodes.length)})
          </h3>
          <EpisodeBrowser
            episodes={episodes}
            isLoading={episodesQuery.isPending}
            departments={departments}
            projectId={safeProjectId}
          />
        </section>

        {/* Bottom Row: Memory + Insights */}
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "16px" }}>
          <section className="section-card">
            <h3 style={{ margin: "0 0 12px 0" }}>
              Agent Memory
              {activeDept ? ` \u2014 ${activeDept.name}` : ""}
            </h3>
            <AgentMemoryViewer
              memory={memoryQuery.data ?? null}
              stats={statsQuery.data ?? null}
              isLoading={memoryQuery.isPending && !!activeDeptId}
            />
          </section>

          <section className="section-card">
            <h3 style={{ margin: "0 0 12px 0" }}>
              Insights ({String(insights.length)})
            </h3>
            <InsightList
              insights={insights}
              isLoading={insightsQuery.isPending}
            />
          </section>
        </div>
      </div>
    </PageShell>
  );
}
