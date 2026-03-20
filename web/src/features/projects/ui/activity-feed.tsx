import { useExecutionStore } from "../store/execution-store";
import type { WsEvent } from "@/shared/types/project-types";
import {
  OPPORTUNITY_CATEGORY_LABELS,
  buildProposalReviewSummary,
  getProposalCategory,
} from "../model/opportunity-metadata";

function formatRelativeTime(timestamp: number): string {
  const diff = Math.floor((Date.now() - timestamp) / 1000);
  if (diff < 5) return "just now";
  if (diff < 60) return `${String(diff)}s ago`;
  if (diff < 3600) return `${String(Math.floor(diff / 60))}m ago`;
  return `${String(Math.floor(diff / 3600))}h ago`;
}

interface EventDisplay {
  color: string;
  icon: string;
  label: string;
  subText?: string;
}

function getEventDisplay(event: WsEvent): EventDisplay | null {
  switch (event.type) {
    case "task:started":
      return { color: "#4caf50", icon: "\u25CF", label: `Started: ${event.title ?? "task"}` };
    case "task:activity":
      return { color: "#2196f3", icon: "\u25CF", label: event.message };
    case "task:completed":
      return { color: "#4caf50", icon: "\u2713", label: "Completed" };
    case "task:failed":
      return { color: "#f44336", icon: "\u2717", label: `Failed: ${event.error}` };
    case "task:cancelled":
      return { color: "#9e9e9e", icon: "\u2014", label: "Cancelled" };
    case "task:retrying":
      return { color: "#ff9800", icon: "\u21BB", label: `Retrying (${String(event.retryCount)}/${String(event.maxRetries)})` };
    case "agent:stderr":
      return { color: "#f44336", icon: "!", label: event.line.slice(0, 100) };
    case "impact:detected": {
      const fileCount = event.affectedFiles?.length ?? 0;
      const fileSuffix = fileCount > 0 ? ` (${String(fileCount)} file${fileCount > 1 ? "s" : ""})` : "";
      const subText = fileCount > 0
        ? event.affectedFiles.slice(0, 3).map((f: string) => f.split("/").pop() ?? f).join(", ") + (fileCount > 3 ? ` +${String(fileCount - 3)} more` : "")
        : undefined;
      return { color: "#ff9800", icon: "\u26A0", label: `${event.description}${fileSuffix}`, subText };
    }
    case "proposal:created":
      return { color: "#9c27b0", icon: "\u25CF", label: `Proposal: ${event.proposal.title}` };
    case "opportunity:detected":
      return {
        color: "#60a5fa",
        icon: "\u{1F4A1}",
        label: `Review proposal: ${event.proposal.title}`,
        subText: `${OPPORTUNITY_CATEGORY_LABELS[getProposalCategory(event.proposal)]} · ${buildProposalReviewSummary(event.proposal)} · ${event.signals.length} signal(s)`,
      };
    default:
      return null;
  }
}

export function ActivityFeed({ maxItems = 20 }: { maxItems?: number }) {
  const recentEvents = useExecutionStore((s) => s.recentEvents);

  const displayable = recentEvents
    .map((event, index) => {
      const display = getEventDisplay(event);
      if (!display) return null;
      return { event, display, index };
    })
    .filter((item): item is NonNullable<typeof item> => item !== null)
    .slice(0, maxItems);

  if (displayable.length === 0) {
    return null;
  }

  return (
    <section className="section-card" style={{ marginBottom: "16px" }}>
      <h3 style={{ margin: "0 0 12px 0" }}>Activity Feed</h3>
      <div
        style={{
          maxHeight: "300px",
          overflowY: "auto",
          display: "flex",
          flexDirection: "column",
          gap: "6px",
        }}
      >
        {displayable.map((item) => (
          <div
            key={item.index}
            style={{
              display: "flex",
              alignItems: "flex-start",
              gap: "8px",
              fontSize: "13px",
              lineHeight: "1.4",
            }}
          >
            <span
              style={{
                color: item.display.color,
                flexShrink: 0,
                width: "16px",
                textAlign: "center",
                fontWeight: 700,
              }}
            >
              {item.display.icon}
            </span>
            <span
              style={{
                flex: 1,
                overflow: "hidden",
                textOverflow: "ellipsis",
                whiteSpace: "nowrap",
              }}
              title={item.display.subText ?? undefined}
            >
              {item.display.label}
              {item.display.subText ? (
                <span style={{ display: "block", fontSize: "11px", color: "var(--ac-ref-color-slate400, #94a3b8)", whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis" }}>
                  {item.display.subText}
                </span>
              ) : null}
            </span>
            <span
              style={{
                color: "var(--ac-ref-color-slate400, #94a3b8)",
                fontSize: "11px",
                flexShrink: 0,
              }}
            >
              {formatRelativeTime(Date.now())}
            </span>
          </div>
        ))}
      </div>
    </section>
  );
}
