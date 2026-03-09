import type {
  EpisodeDayItem,
  ExperienceTimeline,
} from "@/features/runtime-control/model/runtime-types";

interface DashboardExperienceTimelineSectionProps {
  experienceTimeline?: ExperienceTimeline;
}

function resolveTimelineBarColor(item: EpisodeDayItem) {
  if (item.totalCount === 0) {
    return "rgba(100,116,139,0.15)";
  }

  if (item.failureCount > 0 && item.successCount === 0) {
    return "#f87171";
  }

  if (item.failureCount > 0) {
    return "#fbbf24";
  }

  return "#34d399";
}

export function DashboardExperienceTimelineSection({
  experienceTimeline,
}: DashboardExperienceTimelineSectionProps) {
  if (!experienceTimeline || experienceTimeline.items.length === 0) {
    return null;
  }

  const maxTotal = Math.max(
    1,
    ...experienceTimeline.items.map((timelineItem: EpisodeDayItem) => timelineItem.totalCount),
  );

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
          const barHeight = Math.max(2, Math.round((item.totalCount / maxTotal) * 28));

          return (
            <div
              key={item.date}
              title={`${item.date}: 성공${item.successCount} 실패${item.failureCount}`}
              style={{
                flex: 1,
                height: `${barHeight}px`,
                borderRadius: "2px",
                background: resolveTimelineBarColor(item),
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
        <span>
          {experienceTimeline.items[experienceTimeline.items.length - 1]?.date.slice(5) ?? ""}
        </span>
      </div>
    </div>
  );
}
