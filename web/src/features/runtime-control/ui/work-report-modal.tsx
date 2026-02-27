import { useEffect, useMemo, useRef, useState } from "react";

import { getCycleReport, getCycleReportExportUrl } from "@/features/runtime-control/api/runtime-api";
import type { CycleReport } from "@/features/runtime-control/model/runtime-types";

type WorkReportModalProps = {
  workId: string;
  workdir: string;
  taskTitle: string;
  refetchKey: number;
  onClose: () => void;
};

type ReportSection = {
  title: string;
  body: string;
};

const REPORT_SECTION_TITLES = [
  "한 줄 요약",
  "달성한 성과",
  "비즈니스 의미",
  "주요 결정 사항",
  "어려웠던 점",
  "다음 권장 행동",
] as const;

const REPORT_SECTION_CONFIG: Record<string, { icon: string; colorClass: string }> = {
  "한 줄 요약": { icon: "⚡", colorClass: "amber" },
  "달성한 성과": { icon: "✅", colorClass: "green" },
  "비즈니스 의미": { icon: "💼", colorClass: "blue" },
  "주요 결정 사항": { icon: "🎯", colorClass: "purple" },
  "어려웠던 점": { icon: "🔧", colorClass: "orange" },
  "다음 권장 행동": { icon: "🚀", colorClass: "teal" },
};

function formatInlineMarkdown(text: string) {
  const parts = text.split(/\*\*(.+?)\*\*/g);
  return parts.map((part, index) =>
    index % 2 === 1 ? (
      <strong key={index} style={{ color: "#f1f5f9", fontWeight: "700" }}>
        {part}
      </strong>
    ) : (
      part
    ),
  );
}

function renderMarkdownLine(line: string, idx: number) {
  if (line.startsWith("## ")) {
    return (
      <h3
        key={idx}
        style={{
          fontSize: "13px",
          fontWeight: "800",
          color: "#e2e8f0",
          margin: "16px 0 6px",
          letterSpacing: "-0.3px",
        }}
      >
        {line.slice(3)}
      </h3>
    );
  }
  if (line.startsWith("# ")) {
    return (
      <h2
        key={idx}
        style={{
          fontSize: "15px",
          fontWeight: "800",
          color: "#f1f5f9",
          margin: "0 0 12px",
          letterSpacing: "-0.5px",
        }}
      >
        {line.slice(2)}
      </h2>
    );
  }
  if (line.startsWith("---")) {
    return (
      <hr
        key={idx}
        style={{
          border: "none",
          borderTop: "1px solid rgba(255,255,255,0.08)",
          margin: "12px 0",
        }}
      />
    );
  }
  if (line.startsWith("- ") || line.startsWith("* ")) {
    const content = line.slice(2);
    return (
      <div key={idx} style={{ display: "flex", gap: "8px", marginBottom: "4px" }}>
        <span style={{ color: "#60a5fa", flexShrink: 0, marginTop: "1px" }}>•</span>
        <span style={{ fontSize: "12px", color: "#cbd5e1", lineHeight: 1.6 }}>
          {formatInlineMarkdown(content)}
        </span>
      </div>
    );
  }
  if (line.trim() === "") {
    return <div key={idx} style={{ height: "6px" }} />;
  }
  return (
    <p key={idx} style={{ fontSize: "12px", color: "#cbd5e1", lineHeight: 1.7, margin: "0 0 4px" }}>
      {formatInlineMarkdown(line)}
    </p>
  );
}

function normalizeReportSectionTitle(rawTitle: string): string {
  const trimmed = rawTitle
    .trim()
    .replace(/^[-*•\s]+/, "")
    .replace(/^["'`]+|["'`]+$/g, "")
    .replace(/[：:]\s*$/, "")
    .trim();
  const withoutPrefixSymbols = trimmed.replace(/^[^가-힣A-Za-z0-9]+/, "").trim();
  const normalized = withoutPrefixSymbols || trimmed;

  for (const title of REPORT_SECTION_TITLES) {
    if (normalized.includes(title)) {
      return title;
    }
  }
  if (normalized.includes("권장 행동") || normalized.includes("다음 행동")) {
    return "다음 권장 행동";
  }
  if (normalized.includes("업무 보고서")) {
    return "업무 보고서";
  }

  return normalized;
}

function isReportWrapperTitle(title: string): boolean {
  return title.includes("업무 보고서");
}

function cleanReportSectionBody(rawBody: string): string {
  const lines = rawBody.split("\n");
  while (lines.length > 0 && (lines[0].trim() === "" || lines[0].trim() === "---")) {
    lines.shift();
  }
  while (
    lines.length > 0 &&
    (lines[lines.length - 1].trim() === "" || lines[lines.length - 1].trim() === "---")
  ) {
    lines.pop();
  }
  return lines.join("\n").trim();
}

function parseReportSections(content: string): ReportSection[] {
  let body = content;
  if (content.startsWith("---")) {
    const parts = content.split("---");
    body = parts.slice(2).join("---").trim();
  }

  body = body
    .replace(/^#\s+[^\n]+\n/, "")
    .replace(/^\*\*작업 ID\*\*.*\n\*\*작성일\*\*.*\n/, "")
    .trim();

  const sections: ReportSection[] = [];
  const lines = body.split("\n");
  let currentTitle = "";
  let currentLines: string[] = [];

  for (const line of lines) {
    const headingMatch = line.match(/^#{2,3}\s+(.+?)\s*$/);
    if (headingMatch) {
      if (currentTitle) {
        const cleaned = cleanReportSectionBody(currentLines.join("\n"));
        if (cleaned) {
          sections.push({ title: currentTitle, body: cleaned });
        }
      }
      const normalizedTitle = normalizeReportSectionTitle(headingMatch[1] ?? "");
      if (isReportWrapperTitle(normalizedTitle)) {
        currentTitle = "";
        currentLines = [];
        continue;
      }
      currentTitle = normalizedTitle;
      currentLines = [];
    } else if (currentTitle) {
      currentLines.push(line);
    }
  }

  if (currentTitle) {
    const cleaned = cleanReportSectionBody(currentLines.join("\n"));
    if (cleaned) {
      sections.push({ title: currentTitle, body: cleaned });
    }
  }
  return sections;
}

export function WorkReportModal({
  workId,
  workdir,
  taskTitle,
  refetchKey,
  onClose,
}: WorkReportModalProps) {
  const [report, setReport] = useState<CycleReport | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const pollTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  const fetchReport = useRef((cancelled: { value: boolean }) => {
    getCycleReport(workdir, workId)
      .then((result) => {
        if (cancelled.value) {
          return;
        }
        setReport(result);
        setLoading(false);
        if (!result.hasReport) {
          pollTimerRef.current = setTimeout(() => {
            if (!cancelled.value) {
              fetchReport.current(cancelled);
            }
          }, 2000);
        }
      })
      .catch((fetchError) => {
        if (cancelled.value) {
          return;
        }
        setError(String(fetchError));
        setLoading(false);
      });
  });

  useEffect(() => {
    const cancelled = { value: false };
    if (pollTimerRef.current) {
      clearTimeout(pollTimerRef.current);
    }
    setLoading(true);
    setError(null);
    fetchReport.current(cancelled);
    return () => {
      cancelled.value = true;
      if (pollTimerRef.current) {
        clearTimeout(pollTimerRef.current);
      }
    };
  }, [workId, workdir]);

  useEffect(() => {
    if (refetchKey === 0) {
      return;
    }
    const cancelled = { value: false };
    if (pollTimerRef.current) {
      clearTimeout(pollTimerRef.current);
    }
    setLoading(true);
    fetchReport.current(cancelled);
    return () => {
      cancelled.value = true;
    };
  }, [refetchKey]);

  const sections = useMemo(() => {
    if (!report?.hasReport || !report.content) {
      return [];
    }
    return parseReportSections(report.content);
  }, [report?.content, report?.hasReport]);
  const summarySection = sections.find((section) => section.title === "한 줄 요약");
  const cardSections = sections.filter((section) => section.title !== "한 줄 요약");

  const reportPhase = report?.reportPhase ?? "pending";
  const reportPhaseLabel =
    ({
      pending: "대기 중",
      "collecting-history": "히스토리 수집",
      "generating-summary": "요약 생성",
      "saving-summary": "저장",
      "reindexing-history": "히스토리 재인덱싱",
      completed: "완료",
      ready: "완료",
      failed: "실패",
    } as Record<string, string>)[reportPhase] ?? reportPhase;
  const reportPhaseMessage =
    report?.reportPhaseMessage?.trim() || "에이전트들이 업무 결과를 정리하고 있습니다.";

  return (
    <div
      className="report-overlay"
      onClick={(event) => {
        if (event.target === event.currentTarget) {
          onClose();
        }
      }}
    >
      <div className="report-container">
        <div className="report-header">
          <div className="report-header-meta">
            <span className="report-badge-label">CEO 작업 보고서</span>
            <span className="report-badge-done">완료</span>
            {report?.completionPct != null && (
              <span
                style={{
                  fontSize: "11px",
                  fontWeight: 700,
                  padding: "2px 8px",
                  borderRadius: "999px",
                  border: `1px solid ${report.completionPct >= 80 ? "rgba(74,222,128,0.5)" : report.completionPct >= 50 ? "rgba(250,204,21,0.5)" : "rgba(248,113,113,0.5)"}`,
                  background: report.completionPct >= 80 ? "rgba(34,197,94,0.15)" : report.completionPct >= 50 ? "rgba(234,179,8,0.15)" : "rgba(239,68,68,0.15)",
                  color: report.completionPct >= 80 ? "#86efac" : report.completionPct >= 50 ? "#fde68a" : "#fca5a5",
                }}
              >
                REVIEW {report.completionPct}% 달성
              </span>
            )}
          </div>
          <div className="report-header-title">{report?.title || taskTitle}</div>
          <div className="report-header-id">#{workId.slice(0, 8)}…</div>
          <button className="report-close-btn" onClick={onClose}>
            ×
          </button>
        </div>

        <div className="report-body">
          {loading && (
            <div className="report-loading">
              <span className="report-loading-icon">⏳</span>
              <span>{report?.reportPhaseMessage?.trim() || "보고서 생성 상태 확인 중..."}</span>
            </div>
          )}
          {error && <div className="report-error">보고서를 불러오지 못했습니다: {error}</div>}
          {!loading && !error && !report?.hasReport && (
            <div className="report-pending">
              <div className="report-pending-icon">⏱️</div>
              <div className="report-pending-title">보고서 작성 중 · {reportPhaseLabel}</div>
              <div className="report-pending-desc">
                {reportPhaseMessage}
                <br />
                잠시 후 자동으로 갱신됩니다.
              </div>
            </div>
          )}
          {!loading && !error && report?.hasReport && sections.length > 0 && (
            <>
              {summarySection && (
                <div className="report-hero">
                  <div className="report-hero-icon">⚡</div>
                  <div className="report-hero-text">
                    {summarySection.body.replace(/^["']|["']$/g, "")}
                  </div>
                </div>
              )}
              <div className="report-cards-grid">
                {cardSections.map((section) => {
                  const config = REPORT_SECTION_CONFIG[section.title] ?? {
                    icon: "📌",
                    colorClass: "gray",
                  };
                  return (
                    <div key={section.title} className={`report-card report-card-${config.colorClass}`}>
                      <div className="report-card-header">
                        <span className="report-card-icon">{config.icon}</span>
                        <span className="report-card-title">{section.title}</span>
                      </div>
                      <div className="report-card-body">{section.body || "해당 내용 없음"}</div>
                    </div>
                  );
                })}
              </div>
              {sections.length === 0 && (
                <div className="report-raw">
                  {report.content.split("\n").map((line, index) => renderMarkdownLine(line, index))}
                </div>
              )}
            </>
          )}
          {!loading && !error && report?.hasReport && sections.length === 0 && (
            <div className="report-raw">
              {(report.content || "").split("\n").map((line, index) => renderMarkdownLine(line, index))}
            </div>
          )}
        </div>

        {report?.hasReport && (
          <div className="report-footer">
            <span className="report-footer-file">{report.fileName}</span>
            {/* Phase 57: 마크다운 파일 다운로드 */}
            <a
              href={getCycleReportExportUrl(workdir, workId)}
              download={report.fileName || `report-${workId.slice(0, 8)}.md`}
              style={{
                fontSize: "11px",
                color: "#60a5fa",
                textDecoration: "none",
                padding: "2px 8px",
                borderRadius: "6px",
                border: "1px solid rgba(96,165,250,0.4)",
                marginLeft: "8px",
                lineHeight: 1.4,
              }}
            >
              ↓ MD
            </a>
          </div>
        )}
      </div>
    </div>
  );
}
