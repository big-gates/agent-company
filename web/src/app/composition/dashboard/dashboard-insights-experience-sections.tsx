import type {
  AgentHeatmap,
  CycleCompletion,
  DirectiveHistory,
  EpisodeDayItem,
  ExperienceStats,
  ExperienceTimeline,
} from "@/features/runtime-control/model/runtime-types";
import {
  DashboardExperienceFailureBanner,
  DashboardExperienceHealthScorePanel,
  DashboardExperienceInsightsPanel,
  DashboardExperienceRecentEpisodesPanel,
  DashboardExperienceSummaryCards,
  DashboardExperienceTopAgentsPanel,
} from "./dashboard-experience-analytics-panels";

interface DashboardExperienceAnalyticsSectionProps {
  experienceStats?: ExperienceStats;
}

interface DashboardAgentHeatmapSectionProps {
  agentHeatmap?: AgentHeatmap;
}

interface DashboardCycleCompletionSectionProps {
  cycleCompletion?: CycleCompletion;
}

interface DashboardDirectiveHistorySectionProps {
  directiveHistory?: DirectiveHistory;
}

interface DashboardExperienceTimelineSectionProps {
  experienceTimeline?: ExperienceTimeline;
}

export function DashboardExperienceAnalyticsSection({
  experienceStats,
}: DashboardExperienceAnalyticsSectionProps) {
  if (!experienceStats || experienceStats.totalEpisodes === 0) {
    return (
      <div
        style={{
          marginTop: "10px",
          paddingTop: "10px",
          borderTop: "1px solid rgba(148, 163, 184, 0.18)",
        }}
      >
        <div
          style={{
            display: "flex",
            justifyContent: "space-between",
            alignItems: "center",
            marginBottom: "8px",
          }}
        >
          <strong style={{ fontSize: "12px", color: "#e2e8f0" }}>
            Experience Analytics
          </strong>
          <span style={{ fontSize: "11px", color: "#94a3b8" }}>수집 대기</span>
        </div>
        <p className="ceo-feedback-meta" style={{ margin: 0 }}>
          사이클 완료 후 경험 데이터가 쌓이면 통계가 표시됩니다.
        </p>
      </div>
    );
  }

  return (
    <div
      style={{
        marginTop: "10px",
        paddingTop: "10px",
        borderTop: "1px solid rgba(148, 163, 184, 0.18)",
      }}
    >
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          marginBottom: "8px",
        }}
      >
        <strong style={{ fontSize: "12px", color: "#e2e8f0" }}>
          Experience Analytics
        </strong>
        <span style={{ fontSize: "11px", color: "#94a3b8" }}>
          총 {experienceStats.totalEpisodes}개 에피소드
        </span>
      </div>
      <div style={{ display: "grid", gap: "8px" }}>
        <DashboardExperienceFailureBanner experienceStats={experienceStats} />
        <DashboardExperienceSummaryCards experienceStats={experienceStats} />
        <DashboardExperienceInsightsPanel experienceStats={experienceStats} />
        <DashboardExperienceRecentEpisodesPanel experienceStats={experienceStats} />
        <DashboardExperienceHealthScorePanel experienceStats={experienceStats} />
        <DashboardExperienceTopAgentsPanel experienceStats={experienceStats} />
      </div>
    </div>
  );
}

export function DashboardAgentHeatmapSection({
  agentHeatmap,
}: DashboardAgentHeatmapSectionProps) {
  if (!agentHeatmap || agentHeatmap.rows.length === 0) {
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
      <div style={{ fontSize: "11px", color: "#94a3b8", marginBottom: "8px" }}>
        에이전트 × 단계 성공률 히트맵
      </div>
      <div
        style={{
          display: "grid",
          gridTemplateColumns: `140px repeat(${agentHeatmap.stages.length}, 1fr)`,
          gap: "3px",
          marginBottom: "4px",
        }}
      >
        <div style={{ fontSize: "10px", color: "#64748b" }}>에이전트</div>
        {agentHeatmap.stages.map((stage) => (
          <div key={stage} style={{ fontSize: "10px", color: "#64748b", textAlign: "center" }}>
            {stage}
          </div>
        ))}
      </div>
      {agentHeatmap.rows.map((row) => (
        <div
          key={row.agentId}
          style={{
            display: "grid",
            gridTemplateColumns: `140px repeat(${agentHeatmap.stages.length}, 1fr)`,
            gap: "3px",
            marginBottom: "3px",
          }}
        >
          <div
            style={{
              fontSize: "10px",
              color: "#cbd5e1",
              overflow: "hidden",
              textOverflow: "ellipsis",
              whiteSpace: "nowrap",
            }}
            title={row.agentId}
          >
            {row.agentId}
          </div>
          {agentHeatmap.stages.map((stage) => {
            const rate = row.stageSuccessRates[stage];
            const total = row.stageTotalCounts[stage] ?? 0;
            const background =
              rate === undefined
                ? "rgba(30,41,59,0.4)"
                : rate >= 0.8
                  ? "rgba(52,211,153,0.25)"
                  : rate >= 0.5
                    ? "rgba(251,191,36,0.25)"
                    : "rgba(248,113,113,0.25)";
            const textColor =
              rate === undefined
                ? "#475569"
                : rate >= 0.8
                  ? "#34d399"
                  : rate >= 0.5
                    ? "#fbbf24"
                    : "#f87171";
            return (
              <div
                key={stage}
                title={
                  rate !== undefined
                    ? `${stage}: ${(rate * 100).toFixed(0)}% (${total}건)`
                    : `${stage}: 데이터 없음`
                }
                style={{
                  textAlign: "center",
                  fontSize: "10px",
                  background,
                  borderRadius: "4px",
                  padding: "2px 0",
                  color: textColor,
                }}
              >
                {rate !== undefined ? `${(rate * 100).toFixed(0)}%` : "—"}
              </div>
            );
          })}
        </div>
      ))}
    </div>
  );
}

export function DashboardCycleCompletionSection({
  cycleCompletion,
}: DashboardCycleCompletionSectionProps) {
  if (!cycleCompletion) {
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
        사이클 완료율
      </div>
      <div style={{ display: "flex", gap: 16, alignItems: "center" }}>
        <div style={{ textAlign: "center" }}>
          <div
            style={{
              fontSize: 28,
              fontWeight: 700,
              color:
                cycleCompletion.successRate >= 0.7
                  ? "#4ade80"
                  : cycleCompletion.successRate >= 0.4
                    ? "#facc15"
                    : "#f87171",
            }}
          >
            {Math.round(cycleCompletion.successRate * 100)}%
          </div>
          <div style={{ fontSize: 11, color: "#888" }}>성공률</div>
        </div>
        <div style={{ flex: 1, display: "grid", gridTemplateColumns: "1fr 1fr 1fr", gap: 8 }}>
          <div
            style={{ textAlign: "center", background: "#0f0f1a", borderRadius: 6, padding: "8px 4px" }}
          >
            <div style={{ fontSize: 18, fontWeight: 700, color: "#e0e0e0" }}>
              {cycleCompletion.totalCycles}
            </div>
            <div style={{ fontSize: 10, color: "#666" }}>전체</div>
          </div>
          <div
            style={{ textAlign: "center", background: "#0f0f1a", borderRadius: 6, padding: "8px 4px" }}
          >
            <div style={{ fontSize: 18, fontWeight: 700, color: "#4ade80" }}>
              {cycleCompletion.successCount}
            </div>
            <div style={{ fontSize: 10, color: "#666" }}>성공</div>
          </div>
          <div
            style={{ textAlign: "center", background: "#0f0f1a", borderRadius: 6, padding: "8px 4px" }}
          >
            <div style={{ fontSize: 18, fontWeight: 700, color: "#f87171" }}>
              {cycleCompletion.failureCount}
            </div>
            <div style={{ fontSize: 10, color: "#666" }}>실패</div>
          </div>
        </div>
      </div>
    </div>
  );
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
