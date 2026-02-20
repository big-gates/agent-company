#!/usr/bin/env node
import fs from "node:fs";
import path from "node:path";

function readNdjson(filePath) {
  if (!filePath || !fs.existsSync(filePath)) {
    return [];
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
    .filter((value) => value !== null);
}

function ensureModeBucket(summary, mode) {
  if (!summary.approvalByMode[mode]) {
    summary.approvalByMode[mode] = {
      total: 0,
      allowed: 0,
      denied: 0,
      requiresUserApproval: 0,
      risk: {
        low: 0,
        high: 0,
        unknown: 0,
      },
    };
  }
  return summary.approvalByMode[mode];
}

function aggregate(metricsEvents) {
  const summary = {
    generatedAt: new Date().toISOString(),
    totals: {
      modeChanged: 0,
      approvalValidated: 0,
    },
    approvalByMode: {},
    missingWorkIdCount: 0,
  };

  for (const event of metricsEvents) {
    if (event?.eventType === "mode.changed") {
      summary.totals.modeChanged += 1;
      continue;
    }

    if (event?.eventType !== "approval.validated") {
      continue;
    }

    summary.totals.approvalValidated += 1;
    const mode = String(event.operatingMode || "governed");
    const bucket = ensureModeBucket(summary, mode);
    bucket.total += 1;

    if (event.allowed === true) {
      bucket.allowed += 1;
    } else {
      bucket.denied += 1;
    }

    if (event.requiresUserApproval === true) {
      bucket.requiresUserApproval += 1;
    }

    const risk = String(event.riskLevel || "unknown");
    if (risk === "low" || risk === "high" || risk === "unknown") {
      bucket.risk[risk] += 1;
    } else {
      bucket.risk.unknown += 1;
    }

    if (!event.workId || String(event.workId).trim().length === 0) {
      summary.missingWorkIdCount += 1;
    }
  }

  return summary;
}

function main() {
  const metricsPath = process.argv[2];

  if (!metricsPath) {
    console.error(
      "usage: node tools/metrics/aggregate-mode-kpi.mjs <metrics.ndjson path>",
    );
    process.exit(1);
  }

  const absoluteMetricsPath = path.resolve(metricsPath);
  const events = readNdjson(absoluteMetricsPath);
  const summary = aggregate(events);
  summary.sourcePath = absoluteMetricsPath;
  console.log(JSON.stringify(summary, null, 2));
}

main();
