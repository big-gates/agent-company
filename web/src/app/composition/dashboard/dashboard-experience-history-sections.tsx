import type {
  DirectiveHistory,
  EpisodeDayItem,
  ExperienceTimeline,
} from "@/features/runtime-control/model/runtime-types";

interface DashboardDirectiveHistorySectionProps {
  directiveHistory?: DirectiveHistory;
}

interface DashboardExperienceTimelineSectionProps {
  experienceTimeline?: ExperienceTimeline;
}

export function DashboardDirectiveHistorySection({
  directiveHistory,
}: DashboardDirectiveHistorySectionProps) {
  if (!directiveHistory || directiveHistory.items.length === 0) {
    return null;
  }

  return (
    <div
      style={{
        background: "#1a1a2e",
        border: "1px solid #333",
        borderRadius: 8,
        padding: 16,
        marginBottom: 16,
        marginTop: 8,
      }}
    >
      <div style={{ fontWeight: 700, color: "#e0e0e0", marginBottom: 8, fontSize: 12 }}>
        CEO 지시 이력
      </div>
      <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
        {directiveHistory.items.slice(0, 5).map((item) => {
          const successRate =
            item.episodeCount > 0 ? item.successCount / item.episodeCount : null;
          const dotColor =
            successRate === null
              ? "#888"
              : successRate >= 0.7
                ? "#4ade80"
                : successRate >= 0.4
                  ? "#facc15"
                  : "#f87171";
          return (
            <div
              key={item.directiveId}
              style={{
                display: "flex",
                alignItems: "center",
                gap: 8,
                background: "#0f0f1a",
                borderRadius: 6,
                padding: "6px 10px",
              }}
            >
              <div
                style={{
                  width: 8,
                  height: 8,
                  borderRadius: "50%",
                  background: dotColor,
                  flexShrink: 0,
                }}
              />
              <div
                style={{
                  flex: 1,
                  fontSize: 11,
                  color: "#ccc",
                  overflow: "hidden",
                  textOverflow: "ellipsis",
                  whiteSpace: "nowrap",
                }}
              >
                {item.instructionPreview}
              </div>
              <div style={{ fontSize: 10, color: "#888", flexShrink: 0 }}>
                ep:{item.episodeCount}
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
}

export function DashboardExperienceTimelineSection({
  experienceTimeline,
}: DashboardExperienceTimelineSectionProps) {
  if (!experienceTimeline || experienceTimeline.items.length === 0) {
    return null;
  }

  return (
    <div
      style={{
        borderRadius: "10px",
        border: "1px solid rgba(148, 163, 184, 0.18)",
        background: "rgba(15, 23, 42, 0.5)",
        padding: "8px 10px",
        marginTop: "8px",
      }}
    >
      <div
        style={{
          fontSize: "11px",
          color: "#94a3b8",
          marginBottom: "6px",
        }}
      >
        최근 {experienceTimeline.days}일 활동
      </div>
      <div
        style={{
          display: "flex",
          alignItems: "flex-end",
          gap: "2px",
          height: "32px",
        }}
      >
        {experienceTimeline.items.map((item: EpisodeDayItem) => {
          const maxTotal = Math.max(
            1,
            ...experienceTimeline.items.map(
              (timelineItem: EpisodeDayItem) => timelineItem.totalCount,
            ),
          );
          const barHeight = Math.max(2, Math.round((item.totalCount / maxTotal) * 28));
          const hasFailure = item.failureCount > 0;
          const allFailed = item.failureCount > 0 && item.successCount === 0;
          return (
            <div
              key={item.date}
              title={`${item.date}: 성공${item.successCount} 실패${item.failureCount}`}
              style={{
                flex: 1,
                height: `${barHeight}px`,
                borderRadius: "2px",
                background:
                  item.totalCount === 0
                    ? "rgba(100,116,139,0.15)"
                    : allFailed
                      ? "#f87171"
                      : hasFailure
                        ? "#fbbf24"
                        : "#34d399",
                cursor: "default",
                alignSelf: "flex-end",
                minHeight: "2px",
              }}
            />
          );
        })}
      </div>
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          fontSize: "9px",
          color: "#475569",
          marginTop: "2px",
        }}
      >
        <span>{experienceTimeline.items[0]?.date.slice(5) ?? ""}</span>
        <span>{experienceTimeline.items[experienceTimeline.items.length - 1]?.date.slice(5) ?? ""}</span>
      </div>
    </div>
  );
}
