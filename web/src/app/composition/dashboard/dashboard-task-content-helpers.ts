import type { WorkTask } from "@/features/runtime-control/model/runtime-types";
import { isCompletedTaskStatus } from "@/features/runtime-control/model/runtime-stage";

type CodeChangeDodEvidenceItem = {
  key: "orchestratorBriefConfirmed" | "workerReviewed" | "dashboardReflected";
  label: string;
  pattern: RegExp;
};

export type CodeChangeDodEvidence = Array<{
  key: CodeChangeDodEvidenceItem["key"];
  label: string;
  passed: boolean;
}>;

const CODE_CHANGE_DOD_EVIDENCE_ITEMS: CodeChangeDodEvidenceItem[] = [
  {
    key: "orchestratorBriefConfirmed",
    label: "Orchestrator brief 확정",
    pattern: /(?:orchestrator|chief)\s*brief.*(?:작성|확정)|(?:orchestrator|chief)\s*brief.*confirmed/i,
  },
  {
    key: "workerReviewed",
    label: "Worker 리뷰 완료",
    pattern: /worker.*리뷰|worker.*reviewed|lead\s*\/?\s*member.*리뷰|lead\s*\/?\s*member.*reviewed/i,
  },
  {
    key: "dashboardReflected",
    label: "CEO Dashboard 반영",
    pattern: /ceo.*(?:dashboard|대시보드).*(?:반영|reflected)|(?:dashboard|대시보드).*(?:reflected|반영)/i,
  },
];

export function extractRelatedWorkId(task: WorkTask): string | null {
  const candidates = [task.title, ...(task.dod ?? [])]
    .map((value) => value?.trim())
    .filter((value): value is string => Boolean(value));
  const patterns = [
    /\[follow-up:(work-[^\]\s]+)\]/i,
    /\b(?:relatedWorkId|originWorkId)\s*[:=]\s*(work-[a-z0-9-]+)/i,
    /\brelated\s*[:=]\s*(work-[a-z0-9-]+)/i,
    /\(\s*related:\s*(work-[^) \t]+)\s*\)/i,
  ];

  for (const text of candidates) {
    for (const pattern of patterns) {
      const matched = text.match(pattern);
      const candidate = matched?.[1]?.trim();
      if (candidate && candidate !== task.workId) {
        return candidate;
      }
    }
  }

  return null;
}

export function toFriendlyTaskTitle(task: WorkTask): string {
  const base = task.title?.trim();
  if (!base) {
    return task.workId;
  }

  const normalized = base
    .replace(/^\[follow-up:[^\]]+\]\s*/i, "")
    .replace(/COMPOUND\s+후속\s+작업\s+착수/gi, "후속 작업 진행")
    .replace(
      /\s*[-|]\s*(?:originWorkId|relatedWorkId|originTitle|relatedTitle|internalMarker)\s*:\s*.*$/i,
      "",
    )
    .replace(/\s+/g, " ")
    .trim();

  return normalized || base;
}

export function buildCodeChangeDodEvidence(task: WorkTask): CodeChangeDodEvidence | null {
  const dodLines = (task.dod ?? [])
    .map((line) => line.trim())
    .filter((line) => line.length > 0);
  if (dodLines.length === 0) {
    return null;
  }

  const matchedKeys = new Set<CodeChangeDodEvidenceItem["key"]>();
  for (const line of dodLines) {
    for (const item of CODE_CHANGE_DOD_EVIDENCE_ITEMS) {
      if (item.pattern.test(line)) {
        matchedKeys.add(item.key);
      }
    }
  }

  if (matchedKeys.size !== CODE_CHANGE_DOD_EVIDENCE_ITEMS.length) {
    return null;
  }

  const passed = isCompletedTaskStatus(task.status);
  return CODE_CHANGE_DOD_EVIDENCE_ITEMS.map((item) => ({
    key: item.key,
    label: item.label,
    passed,
  }));
}
