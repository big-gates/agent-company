import type { RuntimeMetricsResponse } from "@/features/runtime-control/model/runtime-types";

interface DashboardInsightsStageInputTokenPanelProps {
  stageInputTokenSummaries: RuntimeMetricsResponse["stageInputTokens"];
}

interface DashboardInsightsStageTokenCalibrationPanelProps {
  stageTokenCalibrationSummaries: RuntimeMetricsResponse["stageTokenCalibration"];
}

function buildSummaryCardStyle(minWidth: string, flex: string) {
  return {
    minWidth,
    flex,
    borderRadius: "10px",
    border: "1px solid rgba(148, 163, 184, 0.18)",
    background: "rgba(15, 23, 42, 0.5)",
    padding: "8px 10px",
  } as const;
}

export function DashboardInsightsStageInputTokenPanel({
  stageInputTokenSummaries,
}: DashboardInsightsStageInputTokenPanelProps) {
  return (
    <>
      <div
        style={{
          display: "flex",
          justifyContent: "space-between",
          alignItems: "center",
          marginBottom: "8px",
        }}
      >
        <strong style={{ fontSize: "12px", color: "#e2e8f0" }}>
          Stage Input Tokens (p50/p95)
        </strong>
        <span style={{ fontSize: "11px", color: "#94a3b8" }}>
          {stageInputTokenSummaries.length > 0
            ? `samples=${stageInputTokenSummaries.reduce((sum, item) => sum + item.samples, 0)}`
            : "수집 대기"}
        </span>
      </div>
      {stageInputTokenSummaries.length === 0 ? (
        <p className="ceo-feedback-meta" style={{ margin: 0 }}>
          자동 실행 후 metrics에서 stage별 입력 토큰이 집계됩니다.
        </p>
      ) : (
        <div style={{ display: "flex", flexWrap: "wrap", gap: "8px" }}>
          {stageInputTokenSummaries.map((item) => (
            <article key={item.stage} style={buildSummaryCardStyle("140px", "1 1 140px")}>
              <div style={{ fontSize: "11px", color: "#94a3b8" }}>{item.stage}</div>
              <div style={{ fontSize: "14px", color: "#38bdf8", fontWeight: 700 }}>
                {item.p50InputTokens}/{item.p95InputTokens}
              </div>
              <div style={{ fontSize: "10px", color: "#a5b4fc" }}>
                n={item.samples}, latest={item.latestInputTokens}
              </div>
            </article>
          ))}
        </div>
      )}
    </>
  );
}

export function DashboardInsightsStageTokenCalibrationPanel({
  stageTokenCalibrationSummaries,
}: DashboardInsightsStageTokenCalibrationPanelProps) {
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
          Stage Token Calibration (scale p50/p95/latest)
        </strong>
        <span style={{ fontSize: "11px", color: "#94a3b8" }}>
          {stageTokenCalibrationSummaries.length > 0
            ? `samples=${stageTokenCalibrationSummaries.reduce((sum, item) => sum + item.samples, 0)}`
            : "수집 대기"}
        </span>
      </div>
      {stageTokenCalibrationSummaries.length === 0 ? (
        <p className="ceo-feedback-meta" style={{ margin: 0 }}>
          provider usage 토큰이 수집되면 stage별 보정 계수(p50/p95/latest)가 표시됩니다.
        </p>
      ) : (
        <div style={{ display: "flex", flexWrap: "wrap", gap: "8px" }}>
          {stageTokenCalibrationSummaries.map((item) => (
            <article
              key={`calibration-${item.stage}`}
              style={buildSummaryCardStyle("180px", "1 1 180px")}
            >
              <div style={{ fontSize: "11px", color: "#94a3b8" }}>{item.stage}</div>
              <div style={{ fontSize: "14px", color: "#22d3ee", fontWeight: 700 }}>
                {item.p50Scale.toFixed(2)}/{item.p95Scale.toFixed(2)}/
                {item.latestScale.toFixed(2)}
              </div>
              <div style={{ fontSize: "10px", color: "#a5b4fc" }}>
                n={item.samples}, avg|err|={item.avgAbsErrorTokens.toFixed(1)}
              </div>
            </article>
          ))}
        </div>
      )}
    </div>
  );
}
