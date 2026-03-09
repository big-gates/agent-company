export function toFriendlyOrgLevelLabel(level: string) {
  if (level === "orchestrator") {
    return "총괄";
  }

  if (level === "worker") {
    return "실행";
  }

  return level;
}

export function truncateMessage(value: string, max = 78) {
  if (value.length <= max) {
    return value;
  }

  return `${value.slice(0, max - 1)}…`;
}

export function formatRelativeTime(timestamp: string, nowMs: number) {
  const parsed = Date.parse(timestamp);
  if (!Number.isFinite(parsed)) {
    return "시간 미확인";
  }

  const diff = Math.max(0, nowMs - parsed);
  const sec = Math.floor(diff / 1000);

  if (sec < 5) return "방금 전";
  if (sec < 60) return `${sec}초 전`;

  const min = Math.floor(sec / 60);
  if (min < 60) return `${min}분 전`;

  const hour = Math.floor(min / 60);
  if (hour < 24) return `${hour}시간 전`;

  const day = Math.floor(hour / 24);
  return `${day}일 전`;
}

export function formatScalingDecision(decision: {
  roleType: string;
  action: string;
  delta: number;
}) {
  return `${decision.roleType}:${decision.action}(${decision.delta})`;
}
