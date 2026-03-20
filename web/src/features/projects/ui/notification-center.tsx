import { useState } from "react";
import { Link } from "react-router-dom";

import { useExecutionStore } from "../store/execution-store";
import type { WsEvent } from "@/shared/types/project-types";
import {
  OPPORTUNITY_CATEGORY_LABELS,
  formatPercent,
  getProposalCategory,
  getProposalConfidence,
} from "../model/opportunity-metadata";

interface Notification {
  id: string;
  type: string;
  title: string;
  detail: string;
  timestamp: number;
  read: boolean;
  linkTo?: string;
}

function eventToNotification(
  event: WsEvent,
  projectId: string,
  index: number,
): Notification | null {
  const ts = Date.now() - index * 100; // approximate ordering

  switch (event.type) {
    case "impact:detected":
      return {
        id: `impact-${index}`,
        type: "impact",
        title: "Impact Detected",
        detail: event.description,
        timestamp: ts,
        read: false,
        linkTo: `/projects/${encodeURIComponent(projectId)}`,
      };
    case "proposal:created":
      return {
        id: `proposal-${event.proposal.id}`,
        type: "proposal",
        title: "New Proposal",
        detail: event.proposal.title,
        timestamp: ts,
        read: false,
        linkTo: `/projects/${encodeURIComponent(projectId)}/proposals/${encodeURIComponent(event.proposal.id)}`,
      };
    case "opportunity:detected":
      return {
        id: `opportunity-${event.proposal.id}`,
        type: "opportunity",
        title: "Review Opportunity",
        detail: `${event.proposal.title} · ${OPPORTUNITY_CATEGORY_LABELS[getProposalCategory(event.proposal)]} · Confidence ${formatPercent(getProposalConfidence(event.proposal))}`,
        timestamp: ts,
        read: false,
        linkTo: `/projects/${encodeURIComponent(projectId)}/proposals/${encodeURIComponent(event.proposal.id)}`,
      };
    case "task:failed":
      return {
        id: `failed-${event.taskId}`,
        type: "failure",
        title: "Task Failed",
        detail: event.error,
        timestamp: ts,
        read: false,
        linkTo: `/projects/${encodeURIComponent(projectId)}/kanban`,
      };
    case "task:completed":
      return {
        id: `completed-${event.taskId}`,
        type: "success",
        title: "Task Completed",
        detail: event.result.summary,
        timestamp: ts,
        read: false,
      };
    case "task:waiting_for_input":
      return {
        id: `waiting-${event.taskId}`,
        type: "waiting",
        title: "Agent Question",
        detail: event.question,
        timestamp: ts,
        read: false,
        linkTo: `/projects/${encodeURIComponent(projectId)}`,
      };
    case "suggestion:new":
      return {
        id: `suggestion-${event.suggestion.id}`,
        type: "suggestion",
        title: event.suggestion.auto_executed
          ? "Auto-Executed Suggestion"
          : "New Suggestion",
        detail: event.suggestion.title,
        timestamp: ts,
        read: false,
        linkTo: `/projects/${encodeURIComponent(projectId)}`,
      };
    case "suggestion:auto_executed":
      return {
        id: `auto-exec-${event.suggestionId}`,
        type: "auto_execution",
        title: "Auto-Executed",
        detail: event.action,
        timestamp: ts,
        read: false,
        linkTo: `/projects/${encodeURIComponent(projectId)}`,
      };
    default:
      return null;
  }
}

const TYPE_STYLES: Record<string, { color: string; icon: string }> = {
  impact: { color: "#ff9800", icon: "\u26A0" },
  proposal: { color: "#9c27b0", icon: "\u{1F4E5}" },
  opportunity: { color: "#60a5fa", icon: "\u{1F4A1}" },
  failure: { color: "#f44336", icon: "\u2717" },
  success: { color: "#4caf50", icon: "\u2713" },
  waiting: { color: "#f59e0b", icon: "\u2753" },
  suggestion: { color: "#3b82f6", icon: "\u{1F4AC}" },
  auto_execution: { color: "#8b5cf6", icon: "\u26A1" },
};

function formatAge(ts: number): string {
  const diff = Math.floor((Date.now() - ts) / 1000);
  if (diff < 60) return `${diff}s ago`;
  if (diff < 3600) return `${Math.floor(diff / 60)}m ago`;
  return `${Math.floor(diff / 3600)}h ago`;
}

export function NotificationCenter({ projectId }: { projectId: string }) {
  const [isOpen, setIsOpen] = useState(false);
  const [readIds, setReadIds] = useState<Set<string>>(new Set());
  const recentEvents = useExecutionStore((s) => s.recentEvents);

  const notifications = recentEvents
    .map((ev, i) => eventToNotification(ev, projectId, i))
    .filter((n): n is Notification => n !== null)
    .slice(0, 20);

  const unreadCount = notifications.filter((n) => !readIds.has(n.id)).length;

  function markRead(id: string) {
    setReadIds((prev) => new Set([...prev, id]));
  }

  function markAllRead() {
    setReadIds(new Set(notifications.map((n) => n.id)));
  }

  return (
    <div className="notification-center">
      <button
        type="button"
        className="notification-bell"
        onClick={() => setIsOpen((p) => !p)}
        title={`${unreadCount} unread notifications`}
      >
        {"\u{1F514}"}
        {unreadCount > 0 ? (
          <span className="notification-badge">{String(unreadCount)}</span>
        ) : null}
      </button>

      {isOpen ? (
        <div className="notification-panel">
          <div className="notification-panel-header">
            <h4 style={{ margin: 0 }}>Notifications</h4>
            {unreadCount > 0 ? (
              <button
                type="button"
                className="notification-mark-all"
                onClick={markAllRead}
              >
                Mark all read
              </button>
            ) : null}
          </div>

          <div className="notification-list">
            {notifications.length === 0 ? (
              <div className="notification-empty">No notifications</div>
            ) : null}
            {notifications.map((n) => {
              const style = TYPE_STYLES[n.type] ?? TYPE_STYLES.success;
              const isRead = readIds.has(n.id);

              const content = (
                <div
                  className={`notification-item${isRead ? " read" : ""}`}
                  onClick={() => markRead(n.id)}
                >
                  <span
                    className="notification-icon"
                    style={{ color: style.color }}
                  >
                    {style.icon}
                  </span>
                  <div className="notification-body">
                    <div className="notification-title">{n.title}</div>
                    <div className="notification-detail">{n.detail}</div>
                  </div>
                  <span className="notification-time">
                    {formatAge(n.timestamp)}
                  </span>
                </div>
              );

              if (n.linkTo) {
                return (
                  <Link
                    key={n.id}
                    to={n.linkTo}
                    style={{ textDecoration: "none", color: "inherit" }}
                    onClick={() => {
                      markRead(n.id);
                      setIsOpen(false);
                    }}
                  >
                    {content}
                  </Link>
                );
              }
              return <div key={n.id}>{content}</div>;
            })}
          </div>
        </div>
      ) : null}
    </div>
  );
}
