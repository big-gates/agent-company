#!/usr/bin/env node
import fs from "node:fs";
import path from "node:path";

function usage() {
  console.error(
    [
      "usage:",
      "  node tools/metrics/benchmark-ab-kpi.mjs \\",
      "    --baseline <baseline metrics.ndjson> \\",
      "    --candidate <candidate metrics.ndjson> \\",
      "    [--baseline-changes <baseline changes.json>] \\",
      "    [--candidate-changes <candidate changes.json>] \\",
      "    [--out <output.json>]",
      "",
      "changes.json format (optional):",
      "  {",
      '    "work-xxx": ["web/src/app.tsx", "mcp-server/src/main.rs"],',
      '    "work-yyy": { "paths": ["web/src/..."] }',
      "  }",
    ].join("\n"),
  );
}

function parseArgs(argv) {
  const args = {};
  for (let i = 2; i < argv.length; i += 1) {
    const token = argv[i];
    if (!token.startsWith("--")) {
      continue;
    }
    const key = token.slice(2);
    const value = argv[i + 1];
    if (!value || value.startsWith("--")) {
      args[key] = "true";
      continue;
    }
    args[key] = value;
    i += 1;
  }
  return args;
}

function readNdjson(filePath) {
  if (!fs.existsSync(filePath)) {
    throw new Error(`metrics file not found: ${filePath}`);
  }

  const raw = fs.readFileSync(filePath, "utf8");
  return raw
    .split("\n")
    .map((line) => line.trim())
    .filter((line) => line.length > 0)
    .map((line) => {
      try {
        return JSON.parse(line);
      } catch {
        return null;
      }
    })
    .filter((item) => item && typeof item === "object");
}

function readJson(filePath) {
  if (!filePath) {
    return null;
  }
  if (!fs.existsSync(filePath)) {
    throw new Error(`json file not found: ${filePath}`);
  }
  return JSON.parse(fs.readFileSync(filePath, "utf8"));
}

function toTimestampMs(value) {
  if (typeof value !== "string" || !value.trim()) {
    return null;
  }
  const parsed = Date.parse(value);
  return Number.isFinite(parsed) ? parsed : null;
}

function normalizeBlockedReason(value) {
  if (typeof value !== "string") {
    return "unknown";
  }

  const compact = value.replace(/\s+/g, " ").trim();
  if (!compact) {
    return "unknown";
  }

  const colonIndex = compact.indexOf(":");
  const normalized = colonIndex >= 0 ? compact.slice(colonIndex + 1).trim() : compact;
  return normalized.slice(0, 140) || "unknown";
}

function getChangedPathsByWorkId(changesDoc, workId) {
  if (!changesDoc || typeof changesDoc !== "object") {
    return [];
  }
  const value = changesDoc[workId];
  if (!value) {
    return [];
  }
  if (Array.isArray(value)) {
    return value.map(String);
  }
  if (value && typeof value === "object" && Array.isArray(value.paths)) {
    return value.paths.map(String);
  }
  return [];
}

function ensureWork(map, workId) {
  if (!map.has(workId)) {
    map.set(workId, {
      workId,
      directiveId: null,
      submittedAtMs: null,
      routedAtMs: null,
      firstSeenAtMs: null,
      succeededAtMs: null,
      hadBlocked: false,
      hadReadjustment: false,
      blockedReasons: [],
      manualInterventions: 0,
      hasChangeData: false,
      totalChangedFiles: 0,
      productChangedFiles: 0,
    });
  }
  return map.get(workId);
}

function isManualUserApproval(event) {
  const note = typeof event.note === "string" ? event.note.toLowerCase() : "";
  if (!note) {
    return true;
  }
  return !note.includes("directive auto cycle");
}

function buildWorkSummaries(events, changesDoc) {
  const works = new Map();
  const directiveSubmittedAt = new Map();

  for (const event of events) {
    if (event.eventType === "directive.submitted" && typeof event.directiveId === "string") {
      directiveSubmittedAt.set(event.directiveId, toTimestampMs(event.timestamp));
      continue;
    }

    if (event.eventType === "directive.routed") {
      const workId = typeof event.workId === "string" ? event.workId : null;
      if (!workId) {
        continue;
      }
      const work = ensureWork(works, workId);
      if (typeof event.directiveId === "string") {
        work.directiveId = event.directiveId;
        if (directiveSubmittedAt.has(event.directiveId)) {
          work.submittedAtMs = directiveSubmittedAt.get(event.directiveId) ?? null;
        }
      }
      work.routedAtMs = toTimestampMs(event.timestamp);
      work.firstSeenAtMs = work.routedAtMs ?? work.firstSeenAtMs;
      continue;
    }
  }

  for (const event of events) {
    const workId = typeof event.workId === "string" ? event.workId : null;
    if (!workId) {
      continue;
    }

    const work = ensureWork(works, workId);
    const eventTs = toTimestampMs(event.timestamp);
    if (eventTs !== null) {
      if (work.firstSeenAtMs === null || eventTs < work.firstSeenAtMs) {
        work.firstSeenAtMs = eventTs;
      }
    }

    if (
      (event.eventType === "stage.execution.blocked" || event.eventType === "approval.blocked") &&
      work
    ) {
      work.hadBlocked = true;
      work.blockedReasons.push(normalizeBlockedReason(event.reason));
      continue;
    }

    if (event.eventType === "task.readjustment.created") {
      const sourceWorkId =
        typeof event.fromWorkId === "string" && event.fromWorkId.trim()
          ? event.fromWorkId.trim()
          : workId;
      const source = ensureWork(works, sourceWorkId);
      source.hadReadjustment = true;
      continue;
    }

    if (
      event.eventType === "approval.user-confirmed" &&
      String(event.transitionKey || "") === "COMPOUND->CYCLE_END"
    ) {
      const ts = toTimestampMs(event.timestamp);
      if (ts !== null && (work.succeededAtMs === null || ts < work.succeededAtMs)) {
        work.succeededAtMs = ts;
      }
      if (isManualUserApproval(event)) {
        work.manualInterventions += 1;
      }
    }
  }

  for (const work of works.values()) {
    const changedPaths = getChangedPathsByWorkId(changesDoc, work.workId);
    if (changedPaths.length === 0) {
      continue;
    }
    work.hasChangeData = true;
    const uniquePaths = [...new Set(changedPaths.map((item) => String(item).trim()).filter(Boolean))];
    work.totalChangedFiles = uniquePaths.length;
    work.productChangedFiles = uniquePaths.filter(
      (filePath) =>
        filePath.startsWith("web/src/") || filePath.startsWith("mcp-server/src/"),
    ).length;
  }

  return [...works.values()];
}

function median(values) {
  if (!values.length) {
    return null;
  }
  const sorted = [...values].sort((a, b) => a - b);
  const mid = Math.floor(sorted.length / 2);
  if (sorted.length % 2 === 1) {
    return sorted[mid];
  }
  return (sorted[mid - 1] + sorted[mid]) / 2;
}

function round(value, digits = 4) {
  if (value === null || value === undefined || Number.isNaN(value)) {
    return null;
  }
  const scale = 10 ** digits;
  return Math.round(value * scale) / scale;
}

function summarizeVariant(label, metricsPath, changesPath) {
  const absoluteMetricsPath = path.resolve(metricsPath);
  const absoluteChangesPath = changesPath ? path.resolve(changesPath) : null;
  const events = readNdjson(absoluteMetricsPath);
  const changesDoc = absoluteChangesPath ? readJson(absoluteChangesPath) : null;
  const works = buildWorkSummaries(events, changesDoc);

  const totalTasks = works.length;
  const succeeded = works.filter((work) => work.succeededAtMs !== null);
  const firstPass = works.filter(
    (work) => work.succeededAtMs !== null && !work.hadBlocked && !work.hadReadjustment,
  );
  const blocked = works.filter((work) => work.hadBlocked);
  const timeToGreenSec = succeeded
    .map((work) => {
      const start =
        work.routedAtMs !== null
          ? work.routedAtMs
          : work.submittedAtMs !== null
            ? work.submittedAtMs
            : work.firstSeenAtMs;
      if (start === null || work.succeededAtMs === null) {
        return null;
      }
      const diff = (work.succeededAtMs - start) / 1000;
      return diff >= 0 ? diff : null;
    })
    .filter((value) => value !== null);

  const blockedReasonCounts = {};
  for (const work of blocked) {
    const uniqueReasons = [...new Set(work.blockedReasons)];
    for (const reason of uniqueReasons) {
      blockedReasonCounts[reason] = (blockedReasonCounts[reason] || 0) + 1;
    }
  }

  const manualInterventions = works.reduce(
    (sum, work) => sum + (work.manualInterventions || 0),
    0,
  );

  const withChangeData = works.filter((work) => work.hasChangeData);
  const totalChangedFiles = withChangeData.reduce(
    (sum, work) => sum + work.totalChangedFiles,
    0,
  );
  const productChangedFiles = withChangeData.reduce(
    (sum, work) => sum + work.productChangedFiles,
    0,
  );

  return {
    label,
    sourcePath: absoluteMetricsPath,
    changeSourcePath: absoluteChangesPath,
    runs: totalTasks,
    minimumRunRequirementMet: totalTasks >= 30,
    taskSuccessRate: totalTasks > 0 ? round(succeeded.length / totalTasks) : null,
    firstPassSuccessRate: totalTasks > 0 ? round(firstPass.length / totalTasks) : null,
    medianTimeToGreenSec: round(median(timeToGreenSec), 2),
    blockedRate: totalTasks > 0 ? round(blocked.length / totalTasks) : null,
    blockedRateByReason: Object.entries(blockedReasonCounts)
      .sort((a, b) => b[1] - a[1])
      .map(([reason, count]) => ({ reason, count })),
    manualUserInterventions: manualInterventions,
    avgManualUserInterventionsPerTask:
      totalTasks > 0 ? round(manualInterventions / totalTasks) : null,
    productCodeChangeRatio:
      totalChangedFiles > 0 ? round(productChangedFiles / totalChangedFiles) : null,
    tasksWithChangeData: withChangeData.length,
    totalChangedFiles,
    productChangedFiles,
  };
}

function decideWinner(baseline, candidate) {
  if (!baseline.minimumRunRequirementMet || !candidate.minimumRunRequirementMet) {
    return {
      winner: "inconclusive",
      reason: "변형별 최소 30 run 조건을 충족하지 못했습니다.",
    };
  }

  const hasComparableMetrics =
    baseline.taskSuccessRate !== null &&
    candidate.taskSuccessRate !== null &&
    baseline.medianTimeToGreenSec !== null &&
    candidate.medianTimeToGreenSec !== null &&
    baseline.avgManualUserInterventionsPerTask !== null &&
    candidate.avgManualUserInterventionsPerTask !== null;

  if (!hasComparableMetrics) {
    return {
      winner: "inconclusive",
      reason: "비교 가능한 핵심 KPI 데이터가 부족합니다.",
    };
  }

  const candidateWins =
    candidate.taskSuccessRate > baseline.taskSuccessRate &&
    candidate.medianTimeToGreenSec < baseline.medianTimeToGreenSec &&
    candidate.avgManualUserInterventionsPerTask <
      baseline.avgManualUserInterventionsPerTask;

  const baselineWins =
    baseline.taskSuccessRate > candidate.taskSuccessRate &&
    baseline.medianTimeToGreenSec < candidate.medianTimeToGreenSec &&
    baseline.avgManualUserInterventionsPerTask <
      candidate.avgManualUserInterventionsPerTask;

  if (candidateWins) {
    return {
      winner: "candidate",
      reason: "성공률↑, Time-to-Green↓, 사용자 개입↓ 3개 기준을 모두 만족합니다.",
    };
  }
  if (baselineWins) {
    return {
      winner: "baseline",
      reason: "기준 대비 candidate가 3개 핵심 기준을 동시에 개선하지 못했습니다.",
    };
  }

  return {
    winner: "inconclusive",
    reason: "3개 핵심 기준이 혼합되어 명확한 승자를 결정할 수 없습니다.",
  };
}

function main() {
  const args = parseArgs(process.argv);
  if (!args.baseline || !args.candidate) {
    usage();
    process.exit(1);
  }

  const baseline = summarizeVariant(
    "baseline",
    args.baseline,
    args["baseline-changes"],
  );
  const candidate = summarizeVariant(
    "candidate",
    args.candidate,
    args["candidate-changes"],
  );
  const decision = decideWinner(baseline, candidate);

  const report = {
    generatedAt: new Date().toISOString(),
    baseline,
    candidate,
    deltas: {
      taskSuccessRate: round(
        (candidate.taskSuccessRate ?? 0) - (baseline.taskSuccessRate ?? 0),
      ),
      firstPassSuccessRate: round(
        (candidate.firstPassSuccessRate ?? 0) - (baseline.firstPassSuccessRate ?? 0),
      ),
      medianTimeToGreenSec: round(
        (candidate.medianTimeToGreenSec ?? 0) - (baseline.medianTimeToGreenSec ?? 0),
        2,
      ),
      blockedRate: round((candidate.blockedRate ?? 0) - (baseline.blockedRate ?? 0)),
      avgManualUserInterventionsPerTask: round(
        (candidate.avgManualUserInterventionsPerTask ?? 0) -
          (baseline.avgManualUserInterventionsPerTask ?? 0),
      ),
      productCodeChangeRatio:
        baseline.productCodeChangeRatio !== null && candidate.productCodeChangeRatio !== null
          ? round(candidate.productCodeChangeRatio - baseline.productCodeChangeRatio)
          : null,
    },
    decision,
  };

  const output = JSON.stringify(report, null, 2);
  if (args.out) {
    const outPath = path.resolve(args.out);
    fs.writeFileSync(outPath, `${output}\n`, "utf8");
    console.log(`saved: ${outPath}`);
  } else {
    console.log(output);
  }
}

main();
