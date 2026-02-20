import { useEffect, useRef } from "react";
import { useTerminalStore } from "@/features/agent-management/store/terminal-store";

export function AgentTerminal() {
  const { isOpen, activeAgentId, logs, closeTerminal } = useTerminalStore();
  const scrollRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (scrollRef.current) {
      scrollRef.current.scrollTop = scrollRef.current.scrollHeight;
    }
  }, [logs, activeAgentId]);

  if (!isOpen || !activeAgentId) return null;

  const agentLogs = logs[activeAgentId] || [];

  return (
    <div className="agent-terminal-panel">
      <header className="terminal-header">
        <h3>
          <span className="terminal-prompt">❯</span>
          {activeAgentId} Terminal Output
        </h3>
        <button className="close-terminal" onClick={closeTerminal}>×</button>
      </header>
      <div className="terminal-content" ref={scrollRef}>
        {agentLogs.length === 0 && (
          <div className="terminal-line">
            <span className="terminal-prompt">$</span>
            Waiting for output...
            <span className="terminal-cursor" />
          </div>
        )}
        {agentLogs.map((log, i) => (
          <div key={i} className="terminal-line">
            {i === agentLogs.length - 1 ? (
              <>
                {log}
                <span className="terminal-cursor" />
              </>
            ) : (
              log
            )}
          </div>
        ))}
      </div>
    </div>
  );
}
