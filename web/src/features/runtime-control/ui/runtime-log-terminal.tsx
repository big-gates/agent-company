import { useEffect, useRef, useState } from "react";
import { useTerminalStore } from "@/features/agent-management/store/terminal-store";
import { getLatestLogs } from "@/features/runtime-control/api/runtime-api";

type Props = {
  workdir: string;
  onClose: () => void;
};

export function RuntimeLogTerminal({ workdir, onClose }: Props) {
  const [lines, setLines] = useState<string[]>([]);
  const [isLoading, setIsLoading] = useState(true);
  const globalLogs = useTerminalStore((s) => s.globalLogs);
  const startIndexRef = useRef(0);
  const scrollRef = useRef<HTMLDivElement>(null);

  // 터미널 열 때 파일에서 기존 로그 로드
  useEffect(() => {
    setIsLoading(true);
    // 현재 globalLogs 위치를 기록 (이후 추가되는 것만 실시간 반영)
    startIndexRef.current = globalLogs.length;

    getLatestLogs(workdir)
      .then((content) => {
        const fileLines = content ? content.split("\n").filter(Boolean) : [];
        setLines(fileLines);
      })
      .catch(() => {
        setLines([]);
      })
      .finally(() => setIsLoading(false));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [workdir]);

  // 파일 로드 이후 globalLogs에 추가되는 새 줄만 실시간 반영
  useEffect(() => {
    if (isLoading) return;
    const newLines = globalLogs.slice(startIndexRef.current);
    if (newLines.length === 0) return;
    startIndexRef.current = globalLogs.length;
    setLines((prev) => {
      const next = [...prev, ...newLines];
      return next.length > 5000 ? next.slice(next.length - 5000) : next;
    });
  }, [globalLogs, isLoading]);

  // 새 줄 추가 시 자동 스크롤
  useEffect(() => {
    if (scrollRef.current) {
      scrollRef.current.scrollTop = scrollRef.current.scrollHeight;
    }
  }, [lines]);

  // ESC 키로 닫기
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  return (
    <div
      style={{
        position: "fixed",
        inset: 0,
        zIndex: 9999,
        background: "rgba(0,0,0,0.72)",
        display: "flex",
        alignItems: "center",
        justifyContent: "center",
      }}
      onClick={(e) => { if (e.target === e.currentTarget) onClose(); }}
    >
      <div
        style={{
          width: "min(90vw, 1100px)",
          height: "min(85vh, 800px)",
          background: "#0d1117",
          border: "1px solid rgba(99,102,241,0.35)",
          borderRadius: 10,
          display: "flex",
          flexDirection: "column",
          overflow: "hidden",
          boxShadow: "0 8px 40px rgba(0,0,0,0.7)",
        }}
      >
        {/* Header */}
        <div
          style={{
            display: "flex",
            alignItems: "center",
            justifyContent: "space-between",
            padding: "10px 16px",
            borderBottom: "1px solid rgba(99,102,241,0.2)",
            background: "#161b22",
            flexShrink: 0,
          }}
        >
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            <span style={{ color: "#6366f1", fontFamily: "monospace", fontSize: 14 }}>❯</span>
            <span style={{ color: "#e6edf3", fontSize: 13, fontWeight: 600 }}>
              WORK 단계 터미널 로그
            </span>
            <span style={{ color: "#6b7280", fontSize: 11, fontFamily: "monospace" }}>
              latest.log
            </span>
          </div>
          <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
            <span style={{ color: "#6b7280", fontSize: 11 }}>
              {lines.length}줄 &nbsp;·&nbsp; ESC로 닫기
            </span>
            <button
              onClick={onClose}
              style={{
                background: "transparent",
                border: "none",
                color: "#6b7280",
                cursor: "pointer",
                fontSize: 18,
                lineHeight: 1,
                padding: "0 4px",
              }}
            >
              ×
            </button>
          </div>
        </div>

        {/* Log body */}
        <div
          ref={scrollRef}
          style={{
            flex: 1,
            overflowY: "auto",
            padding: "12px 16px",
            fontFamily: "'JetBrains Mono', 'Fira Code', 'Cascadia Code', monospace",
            fontSize: 12,
            lineHeight: 1.65,
            color: "#e6edf3",
          }}
        >
          {isLoading ? (
            <div style={{ color: "#6b7280" }}>로그 파일 로드 중...</div>
          ) : lines.length === 0 ? (
            <div style={{ color: "#6b7280" }}>
              아직 로그가 없습니다. WORK 단계가 시작되면 여기에 출력됩니다.
            </div>
          ) : (
            lines.map((line, i) => (
              <div
                key={i}
                style={{
                  color: line.startsWith("[stderr]")
                    ? "#f87171"
                    : line.startsWith("[system]")
                    ? "#6b7280"
                    : "#e6edf3",
                  wordBreak: "break-all",
                }}
              >
                {line}
              </div>
            ))
          )}
        </div>
      </div>
    </div>
  );
}
