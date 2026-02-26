#!/usr/bin/env node
import fs from "node:fs";
import path from "node:path";

const REQUIRED_COUNTS = {
  product: 20,
  bugfix: 10,
  refactor: 10,
  opsPolicy: 10,
};

function usage() {
  console.error(
    "usage: node tools/metrics/validate-benchmark-set.mjs <benchmark-taskset.json>",
  );
}

function main() {
  const target = process.argv[2];
  if (!target) {
    usage();
    process.exit(1);
  }

  const resolved = path.resolve(target);
  if (!fs.existsSync(resolved)) {
    console.error(`file not found: ${resolved}`);
    process.exit(1);
  }

  const payload = JSON.parse(fs.readFileSync(resolved, "utf8"));
  const tasks = Array.isArray(payload.tasks) ? payload.tasks : [];
  const counts = {
    product: 0,
    bugfix: 0,
    refactor: 0,
    opsPolicy: 0,
  };

  for (const task of tasks) {
    const category = String(task?.category || "").trim();
    if (category in counts) {
      counts[category] += 1;
    }
  }

  const deficits = Object.entries(REQUIRED_COUNTS)
    .map(([category, required]) => ({
      category,
      required,
      actual: counts[category] || 0,
      missing: Math.max(0, required - (counts[category] || 0)),
    }))
    .filter((item) => item.missing > 0);

  const report = {
    sourcePath: resolved,
    requiredCounts: REQUIRED_COUNTS,
    actualCounts: counts,
    ready: deficits.length === 0,
    deficits,
  };

  console.log(JSON.stringify(report, null, 2));
  process.exit(deficits.length === 0 ? 0 : 2);
}

main();
