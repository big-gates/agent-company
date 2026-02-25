import { useEffect, useMemo, useState } from "react";
import { useQuery } from "@tanstack/react-query";

import { getRuntimeStatus } from "@/features/runtime-control/api/runtime-api";
import { isCompletedTaskStatus } from "@/features/runtime-control/model/runtime-stage";
import type { RuntimeEvent, WorkTask } from "@/features/runtime-control/model/runtime-types";
import { queryKeys } from "@/shared/api/query-keys";

type ReportsHubModalProps = {
  workdirs: string[];
  initialWorkdir: string;
  onClose: () => void;
  onOpenReport: (args: { workdir: string; workId: string; title: string }) => void;
  onWorkdirViewed: (workdir: string, workIds: string[]) => void;
};

function toUiErrorMessage(error: unknown, fallback: string) {
  if (error instanceof Error && error.message.trim()) {
    return error.message;
  }
  return fallback;
}

function parseWorkIdTimestampMs(workId: string): number {
  const pattern = /(\d{8})-(\d{9})/g;
  const matches = [...workId.matchAll(pattern)];
  const latest = matches.at(-1);
  if (!latest) {
    return Number.NEGATIVE_INFINITY;
  }

  const datePart = latest[1];
  const timePart = latest[2];
  const iso = `${datePart.slice(0, 4)}-${datePart.slice(4, 6)}-${datePart.slice(6, 8)}T${timePart.slice(0, 2)}:${timePart.slice(2, 4)}:${timePart.slice(4, 6)}.${timePart.slice(6, 9)}Z`;
  const parsed = Date.parse(iso);
  return Number.isFinite(parsed) ? parsed : Number.NEGATIVE_INFINITY;
}

function sortWorkTasksByLatest(tasks: WorkTask[], events: RuntimeEvent[]): WorkTask[] {
  if (tasks.length <= 1) {
    return tasks;
  }

  const latestEventTimestampByWorkId = new Map<string, number>();
  for (const event of events) {
    const workId = event.workId?.trim();
    if (!workId || workId === "-") {
      continue;
    }

    const parsedTimestamp = Date.parse(event.timestamp || "");
    if (!Number.isFinite(parsedTimestamp)) {
      continue;
    }

    const previous = latestEventTimestampByWorkId.get(workId);
    if (previous === undefined || parsedTimestamp > previous) {
      latestEventTimestampByWorkId.set(workId, parsedTimestamp);
    }
  }

  const originalIndex = new Map<string, number>();
  tasks.forEach((task, index) => {
    originalIndex.set(task.workId, index);
  });

  const resolveTaskTimestamp = (task: WorkTask) => {
    const normalizedWorkId = task.workId?.trim() ?? "";
    const fromEvent = latestEventTimestampByWorkId.get(normalizedWorkId);
    if (typeof fromEvent === "number") {
      return fromEvent;
    }
    return parseWorkIdTimestampMs(normalizedWorkId);
  };

  return [...tasks].sort((a, b) => {
    const timestampDiff = resolveTaskTimestamp(b) - resolveTaskTimestamp(a);
    if (timestampDiff !== 0) {
      return timestampDiff;
    }

    return (originalIndex.get(b.workId) ?? 0) - (originalIndex.get(a.workId) ?? 0);
  });
}

function toWorkdirDisplayName(workdir: string) {
  const normalized = workdir.trim();
  if (!normalized) {
    return "(미지정)";
  }

  const segments = normalized.split(/[\\/]/).filter((segment) => segment.length > 0);
  if (segments.length >= 2) {
    return `${segments[segments.length - 2]}/${segments[segments.length - 1]}`;
  }
  return segments[segments.length - 1] ?? normalized;
}

export function ReportsHubModal({
  workdirs,
  initialWorkdir,
  onClose,
  onOpenReport,
  onWorkdirViewed,
}: ReportsHubModalProps) {
  const [selectedWorkdir, setSelectedWorkdir] = useState(initialWorkdir);

  useEffect(() => {
    setSelectedWorkdir(initialWorkdir);
  }, [initialWorkdir]);

  const statusQuery = useQuery({
    queryKey: queryKeys.runtime.status(selectedWorkdir || "none"),
    queryFn: () => getRuntimeStatus(selectedWorkdir),
    enabled: !!selectedWorkdir,
    staleTime: 5_000,
    refetchInterval: 5_000,
  });

  const completedTasks = useMemo(() => {
    if (!statusQuery.data) {
      return [];
    }

    return sortWorkTasksByLatest(
      statusQuery.data.tasks ?? [],
      statusQuery.data.events ?? [],
    ).filter((task) => isCompletedTaskStatus(task.status));
  }, [statusQuery.data]);

  useEffect(() => {
    if (!selectedWorkdir || completedTasks.length === 0) {
      return;
    }

    onWorkdirViewed(
      selectedWorkdir,
      completedTasks.map((task) => task.workId),
    );
  }, [completedTasks, onWorkdirViewed, selectedWorkdir]);

  return (
    <div
      className="report-hub-overlay"
      onClick={(event) => {
        if (event.target === event.currentTarget) {
          onClose();
        }
      }}
    >
      <div className="report-hub-container">
        <div className="report-hub-header">
          <div>
            <p className="report-hub-eyebrow">Report Center</p>
            <h3 className="report-hub-title">워크디렉토리별 작업 보고서</h3>
          </div>
          <button className="report-close-btn" onClick={onClose} aria-label="보고서 허브 닫기">
            ×
          </button>
        </div>

        <div className="report-hub-controls">
          <label htmlFor="report-hub-workdir">워크디렉토리</label>
          <select
            id="report-hub-workdir"
            value={selectedWorkdir}
            onChange={(event) => setSelectedWorkdir(event.target.value)}
          >
            {workdirs.map((workdir) => (
              <option key={workdir} value={workdir}>
                {toWorkdirDisplayName(workdir)}
              </option>
            ))}
          </select>
          <code>{selectedWorkdir || "-"}</code>
        </div>

        <div className="report-hub-body">
          {!selectedWorkdir ? (
            <p className="report-hub-empty">선택 가능한 워크디렉토리가 없습니다.</p>
          ) : statusQuery.isLoading ? (
            <p className="report-hub-empty">보고서 목록을 불러오는 중...</p>
          ) : statusQuery.isError ? (
            <p className="report-hub-error">
              보고서 목록을 불러오지 못했습니다: {toUiErrorMessage(statusQuery.error, "status 조회 실패")}
            </p>
          ) : completedTasks.length === 0 ? (
            <p className="report-hub-empty">완료된 작업 보고서가 아직 없습니다.</p>
          ) : (
            <div className="report-hub-list">
              {completedTasks.map((task) => (
                <article key={`${selectedWorkdir}-${task.workId}`} className="report-hub-item">
                  <div className="report-hub-item-top">
                    <strong>{task.title || "제목 없음"}</strong>
                    <button
                      type="button"
                      className="report-hub-open-btn"
                      onClick={() =>
                        onOpenReport({
                          workdir: selectedWorkdir,
                          workId: task.workId,
                          title: task.title,
                        })
                      }
                    >
                      내용 보기
                    </button>
                  </div>
                  <p>{task.workId}</p>
                </article>
              ))}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
