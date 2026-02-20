import { useMemo } from "react";
import { useQuery } from "@tanstack/react-query";

import { listCommunicationLogs } from "@/features/communication-log/api/logs-api";
import { useCommunicationLogFilterStore } from "@/features/communication-log/store/communication-log-filter-store";
import { CommunicationLogList } from "@/features/communication-log/ui/communication-log-list";
import { queryKeys } from "@/shared/api/query-keys";
import { PageShell } from "@/shared/ui/components/page-shell";
import { usePageTitle } from "@/shared/ui/hooks/use-page-title";

export function CommunicationLogPage() {
  usePageTitle("커뮤니케이션 로그");

  const { keyword, level, setKeyword, setLevel, reset } = useCommunicationLogFilterStore();

  const logsQuery = useQuery({
    queryKey: queryKeys.logs.list(),
    queryFn: listCommunicationLogs,
  });

  const filteredLogs = useMemo(() => {
    if (!logsQuery.data) {
      return [];
    }

    return logsQuery.data.filter((log) => {
      const byLevel = level === "all" ? true : log.level === level;
      const byKeyword = keyword
        ? `${log.agentName} ${log.message}`.toLowerCase().includes(keyword.toLowerCase())
        : true;

      return byLevel && byKeyword;
    });
  }, [keyword, level, logsQuery.data]);

  return (
    <PageShell
      title="Agent Communication Log"
      description="TanStack Query 기반 서버 상태를 조회하고 Zustand로 필터 상태를 관리합니다."
      actions={
        <button className="button secondary" onClick={reset}>
          필터 초기화
        </button>
      }
    >
      <section className="section-card form-grid">
        <div className="form-field">
          <label htmlFor="keyword">키워드</label>
          <input
            id="keyword"
            placeholder="agent, message 검색"
            value={keyword}
            onChange={(event) => setKeyword(event.target.value)}
          />
        </div>

        <div className="form-field">
          <label htmlFor="level">레벨</label>
          <select
            id="level"
            value={level}
            onChange={(event) =>
              setLevel(event.target.value as "all" | "info" | "warning" | "error")
            }
          >
            <option value="all">all</option>
            <option value="info">info</option>
            <option value="warning">warning</option>
            <option value="error">error</option>
          </select>
        </div>
      </section>

      <section className="section-card">
        {logsQuery.isPending ? <p>로그 로딩 중...</p> : null}
        {logsQuery.isError ? <p>로그를 불러오지 못했습니다.</p> : null}
        {logsQuery.data ? <CommunicationLogList logs={filteredLogs} /> : null}
      </section>
    </PageShell>
  );
}
