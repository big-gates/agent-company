export type LogLevel = "info" | "warning" | "error";

export type CommunicationLogEntry = {
  id: string;
  timestamp: string;
  agentName: string;
  level: LogLevel;
  message: string;
};
