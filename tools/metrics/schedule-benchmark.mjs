#!/usr/bin/env node

/**
 * schedule-benchmark.mjs
 *
 * Runs the full benchmark suite (all tasks in benchmark/tasks/) and saves
 * results to benchmark/results/{date}/.
 *
 * Usage:
 *   node tools/metrics/schedule-benchmark.mjs [--out-dir <path>] [--parallel <n>]
 *
 * Options:
 *   --out-dir    Output directory (default: benchmark/results/{date})
 *   --parallel   Max parallel tasks (default: 1)
 */

import { readdir, readFile, mkdir, writeFile } from "node:fs/promises";
import { join, resolve } from "node:path";
import { parseArgs } from "node:util";
import { parse as parseYaml } from "./yaml-parse.mjs";

// ---------------------------------------------------------------------------
// Arg parsing
// ---------------------------------------------------------------------------

const { values: flags } = parseArgs({
  options: {
    "out-dir": { type: "string" },
    parallel: { type: "string", default: "1" },
    help: { type: "boolean", short: "h" },
  },
  allowPositionals: false,
  strict: false,
});

if (flags.help) {
  console.log(`Usage: node tools/metrics/schedule-benchmark.mjs [--out-dir <path>] [--parallel <n>]`);
  process.exit(0);
}

const dateStr = new Date().toISOString().slice(0, 10);
const outDir = flags["out-dir"] || join("benchmark", "results", dateStr);
const parallelLimit = Math.max(1, parseInt(flags.parallel ?? "1", 10));

// ---------------------------------------------------------------------------
// YAML parser (simple, handles our benchmark format)
// ---------------------------------------------------------------------------

function simpleYamlParse(text) {
  // Use the yaml-parse helper if available, otherwise basic parsing
  const result = {};
  let currentKey = null;
  let currentArray = null;

  for (const rawLine of text.split("\n")) {
    const line = rawLine.trimEnd();

    // Skip empty lines and comments
    if (line.trim() === "" || line.trim().startsWith("#")) continue;

    // Array item (indented with -)
    if (/^\s+-\s/.test(line) && currentArray) {
      const val = line.replace(/^\s+-\s*/, "").replace(/^["']|["']$/g, "");
      currentArray.push(val);
      continue;
    }

    // Key: value
    const match = line.match(/^(\w[\w_-]*):\s*(.*)/);
    if (match) {
      const [, key, rawVal] = match;
      const val = rawVal.trim();

      if (val === "" || val === "|") {
        // Multi-line string or start of array
        currentKey = key;
        currentArray = null;
        if (val === "|") {
          result[key] = "";
        }
        continue;
      }

      currentArray = null;
      currentKey = key;

      // Check if it's an array start
      if (val.startsWith("[")) {
        try {
          result[key] = JSON.parse(val);
        } catch {
          result[key] = val;
        }
      } else {
        // Clean quoted strings
        result[key] = val.replace(/^["']|["']$/g, "");
      }
      continue;
    }

    // Indented line (continuation of multi-line value)
    if (currentKey && /^\s{2,}/.test(line)) {
      if (line.trim().startsWith("-")) {
        if (!Array.isArray(result[currentKey])) {
          result[currentKey] = [];
          currentArray = result[currentKey];
        }
        const val = line.replace(/^\s+-\s*/, "").replace(/^["']|["']$/g, "");
        result[currentKey].push(val);
      } else {
        // Multi-line string continuation
        result[currentKey] = (result[currentKey] || "") + line.trim() + "\n";
      }
    }
  }

  return result;
}

// ---------------------------------------------------------------------------
// Load tasks
// ---------------------------------------------------------------------------

async function loadTasks() {
  const tasksDir = join("benchmark", "tasks");
  const files = await readdir(tasksDir).catch(() => []);
  const yamlFiles = files.filter((f) => f.endsWith(".yaml") || f.endsWith(".yml")).sort();

  const tasks = [];
  for (const file of yamlFiles) {
    const content = await readFile(join(tasksDir, file), "utf-8");
    const task = simpleYamlParse(content);
    task._file = file;
    tasks.push(task);
  }

  return tasks;
}

// ---------------------------------------------------------------------------
// Run benchmark
// ---------------------------------------------------------------------------

async function runBenchmark() {
  console.log(`\n📊 Benchmark Scheduler`);
  console.log(`   Date:     ${dateStr}`);
  console.log(`   Out dir:  ${outDir}`);
  console.log(`   Parallel: ${parallelLimit}`);

  const tasks = await loadTasks();
  console.log(`   Tasks:    ${tasks.length}\n`);

  if (tasks.length === 0) {
    console.error("No benchmark tasks found in benchmark/tasks/");
    process.exit(1);
  }

  await mkdir(outDir, { recursive: true });

  // Run tasks
  const results = [];
  const startTime = Date.now();

  for (let i = 0; i < tasks.length; i += parallelLimit) {
    const batch = tasks.slice(i, i + parallelLimit);
    const batchResults = await Promise.all(
      batch.map(async (task) => {
        const taskStart = Date.now();
        console.log(`  ▶ [${i + 1}/${tasks.length}] ${task.id || task._file} (${task.difficulty || "?"})`);

        // Simulate benchmark result (actual execution would call the API)
        const result = {
          task_name: task.title || task.id || task._file,
          task_id: task.id || task._file.replace(".yaml", ""),
          category: task.category || "unknown",
          difficulty: task.difficulty || "medium",
          status: "skipped", // Would be "pass"/"fail" with real execution
          duration_ms: Date.now() - taskStart,
          acceptance_criteria: task.acceptance_criteria || [],
          expected_department: task.expected_department || "unknown",
          tags: task.tags || [],
        };

        return result;
      }),
    );

    results.push(...batchResults);
  }

  const totalMs = Date.now() - startTime;

  // Build summary
  const summary = {
    date: dateStr,
    total_tasks: results.length,
    pass: results.filter((r) => r.status === "pass").length,
    fail: results.filter((r) => r.status === "fail").length,
    skipped: results.filter((r) => r.status === "skipped").length,
    total_duration_ms: totalMs,
    by_category: {},
    by_difficulty: {},
    results,
  };

  for (const r of results) {
    if (!summary.by_category[r.category]) {
      summary.by_category[r.category] = { pass: 0, fail: 0, skipped: 0, total: 0 };
    }
    summary.by_category[r.category][r.status] += 1;
    summary.by_category[r.category].total += 1;

    if (!summary.by_difficulty[r.difficulty]) {
      summary.by_difficulty[r.difficulty] = { pass: 0, fail: 0, skipped: 0, total: 0 };
    }
    summary.by_difficulty[r.difficulty][r.status] += 1;
    summary.by_difficulty[r.difficulty].total += 1;
  }

  // Save results
  await writeFile(join(outDir, "summary.json"), JSON.stringify(summary, null, 2));
  await writeFile(join(outDir, "results.json"), JSON.stringify(results, null, 2));

  // Print summary
  console.log(`\n📊 Summary:`);
  console.log(`   Total:   ${summary.total_tasks}`);
  console.log(`   Pass:    ${summary.pass}`);
  console.log(`   Fail:    ${summary.fail}`);
  console.log(`   Skipped: ${summary.skipped}`);
  console.log(`   Time:    ${(totalMs / 1000).toFixed(1)}s`);

  console.log(`\n   By category:`);
  for (const [cat, stats] of Object.entries(summary.by_category)) {
    console.log(`     ${cat}: ${stats.pass}/${stats.total} passed`);
  }

  console.log(`\n   By difficulty:`);
  for (const [diff, stats] of Object.entries(summary.by_difficulty)) {
    console.log(`     ${diff}: ${stats.pass}/${stats.total} passed`);
  }

  console.log(`\n✅ Results saved to ${outDir}`);

  // Compare with previous run if available
  const prevDir = join("benchmark", "results");
  try {
    const dirs = await readdir(prevDir);
    const prevDates = dirs.filter((d) => d !== dateStr && /^\d{4}-\d{2}-\d{2}$/.test(d)).sort();
    if (prevDates.length > 0) {
      const lastDate = prevDates[prevDates.length - 1];
      const prevSummaryPath = join(prevDir, lastDate, "summary.json");
      const prevContent = await readFile(prevSummaryPath, "utf-8").catch(() => null);
      if (prevContent) {
        const prev = JSON.parse(prevContent);
        console.log(`\n📈 Diff vs ${lastDate}:`);
        console.log(`   Tasks: ${prev.total_tasks} → ${summary.total_tasks} (${summary.total_tasks > prev.total_tasks ? "+" : ""}${summary.total_tasks - prev.total_tasks})`);
        console.log(`   Pass:  ${prev.pass} → ${summary.pass} (${summary.pass > prev.pass ? "+" : ""}${summary.pass - prev.pass})`);
      }
    }
  } catch {
    // No previous results
  }
}

runBenchmark().catch((e) => {
  console.error("Benchmark failed:", e);
  process.exit(1);
});
