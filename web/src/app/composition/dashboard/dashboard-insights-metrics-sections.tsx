import type { RuntimeMetricsResponse } from "@/features/runtime-control/model/runtime-types";

interface DashboardInsightsKpiRowProps {
  completedTaskCount: number;
  contextWarnings: RuntimeMetricsResponse["contextWarnings"];
  inboxCount: number;
  inProgressTaskCount: number;
}

interface DashboardInsightsMetricsSectionProps {
  contextWarnings: RuntimeMetricsResponse["contextWarnings"];
  stageInputTokenSummaries: RuntimeMetricsResponse["stageInputTokens"];
  stageTokenCalibrationSummaries: RuntimeMetricsResponse["stageTokenCalibration"];
}

export function DashboardInsightsKpiRow({
  completedTaskCount,
  contextWarnings,
  inboxCount,
  inProgressTaskCount,
}: DashboardInsightsKpiRowProps) {
  return (
    <div className="ceo-kpi-row">
      <div className="ceo-kpi-item">
        <span>진행 중</span>
        <strong style={{ color: inProgressTaskCount > 0 ? "#38bdf8" : "#94a3b8" }}>
          {inProgressTaskCount}
        </strong>
      </div>
      <div className="ceo-kpi-divider" />
      <div className="ceo-kpi-item">
        <span>승인 대기</span>
        <strong style={{ color: inboxCount > 0 ? "#fb923c" : "#94a3b8" }}>
          {inboxCount}
        </strong>
      </div>
      <div className="ceo-kpi-divider" />
      <div className="ceo-kpi-item">
        <span>완료</span>
        <strong style={{ color: completedTaskCount > 0 ? "#4ade80" : "#94a3b8" }}>
          {completedTaskCount}
        </strong>
      </div>
      <div className="ceo-kpi-divider" />
      <div className="ceo-kpi-item">
        <span>컨텍스트 경고</span>
        <strong style={{ color: contextWarnings.length > 0 ? "#f59e0b" : "#94a3b8" }}>
          {contextWarnings.length}
        </strong>
      </div>
    </div>
  );
}

export function DashboardInsightsMetricsSection({
  contextWarnings,
  stageInputTokenSummaries,
  stageTokenCalibrationSummaries,
}: DashboardInsightsMetricsSectionProps) {
  const latestContextWarning = contextWarnings[0];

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
            <article
              key={item.stage}
              style={{
                minWidth: "140px",
                flex: "1 1 140px",
                borderRadius: "10px",
                border: "1px solid rgba(148, 163, 184, 0.18)",
                background: "rgba(15, 23, 42, 0.5)",
                padding: "8px 10px",
              }}
            >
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
      {contextWarnings.length > 0 && (
        <div
          style={{
            marginTop: "10px",
            padding: "10px 12px",
            borderRadius: "10px",
            border: "1px solid rgba(245, 158, 11, 0.38)",
            background: "rgba(120, 53, 15, 0.22)",
          }}
        >
          <div style={{ fontSize: "12px", color: "#fbbf24", fontWeight: 700 }}>
            Context Degraded Warning
          </div>
          <div style={{ fontSize: "11px", color: "#fde68a", marginTop: "4px" }}>
            최근 경고 {contextWarnings.length}건
            {latestContextWarning
              ? ` · stage=${latestContextWarning.stage || "unknown"} · agent=${latestContextWarning.agent || "unknown"}`
              : ""}
          </div>
          {latestContextWarning && latestContextWarning.reasons.length > 0 && (
            <ul
              style={{
                margin: "8px 0 0",
                paddingLeft: "18px",
                color: "#fde68a",
                fontSize: "11px",
              }}
            >
              {latestContextWarning.reasons.slice(0, 3).map((reason, index) => (
                <li key={`context-warning-reason-${index}`}>{reason}</li>
              ))}
            </ul>
          )}
        </div>
      )}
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
                style={{
                  minWidth: "180px",
                  flex: "1 1 180px",
                  borderRadius: "10px",
                  border: "1px solid rgba(148, 163, 184, 0.18)",
                  background: "rgba(15, 23, 42, 0.5)",
                  padding: "8px 10px",
                }}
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
    </>
  );
}
