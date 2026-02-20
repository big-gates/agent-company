import type { CommunicationLogEntry } from "@/features/communication-log/model/log-entry";

type CommunicationLogListProps = {
  logs: CommunicationLogEntry[];
};

export function CommunicationLogList({ logs }: CommunicationLogListProps) {
  if (logs.length === 0) {
    return <p>조건에 맞는 로그가 없습니다.</p>;
  }

  return (
    <ul className="log-list">
      {logs.map((log) => (
        <li key={log.id} className="log-item">
          <div className="row">
            <strong>{log.agentName}</strong>
            <span className="badge">{log.level}</span>
            <span>{new Date(log.timestamp).toLocaleString()}</span>
          </div>
          <p>{log.message}</p>
        </li>
      ))}
    </ul>
  );
}
