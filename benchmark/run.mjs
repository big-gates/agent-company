#!/usr/bin/env node
// Benchmark runner for YAML task sets.
// Dependency: js-yaml (npm install js-yaml)

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

// js-yaml must be installed: npm install js-yaml
let yaml;
try {
  yaml = await import("js-yaml");
} catch {
  console.error(
    "Error: js-yaml is required. Install it with: npm install js-yaml",
  );
  process.exit(1);
}

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);

function usage() {
  console.error(
    [
      "usage:",
      "  node benchmark/run.mjs [--taskset benchmark/tasks/] [--out-dir benchmark/results/]",
      "",
      "options:",
      "  --taskset   Directory containing YAML task definitions (default: benchmark/tasks/)",
      "  --out-dir   Directory for result output (default: benchmark/results/)",
      "  --filter    Filter tasks by category (e.g. --filter bugfix)",
      "  --dry-run   Print task summaries without executing",
    ].join("\n"),
  );
}

function parseArgs(argv) {
  const parsed = {};
  for (let i = 2; i < argv.length; i += 1) {
    const token = argv[i];
    if (token === "--help" || token === "-h") {
      parsed.help = true;
      continue;
    }
    if (token === "--dry-run") {
      parsed["dry-run"] = true;
      continue;
    }
    if (!token.startsWith("--")) continue;
    const key = token.slice(2);
    const value = argv[i + 1];
    if (!value || value.startsWith("--")) {
      parsed[key] = "true";
      continue;
    }
    parsed[key] = value;
    i += 1;
  }
  return parsed;
}

function loadYamlTasks(tasksetDir) {
  const resolved = path.resolve(tasksetDir);
  if (!fs.existsSync(resolved)) {
    throw new Error(`taskset directory not found: ${resolved}`);
  }

  const files = fs
    .readdirSync(resolved)
    .filter((f) => f.endsWith(".yaml") || f.endsWith(".yml"))
    .sort();

  const tasks = [];
  for (const file of files) {
    const content = fs.readFileSync(path.join(resolved, file), "utf8");
    const task = yaml.load(content);
    if (task && task.id) {
      tasks.push({ ...task, _source: file });
    }
  }
  return tasks;
}

function printTaskSummary(tasks) {
  console.log(`\nLoaded ${tasks.length} benchmark tasks:\n`);
  console.log(
    "  ID                                 | Difficulty | Category           | Department",
  );
  console.log("  " + "-".length > 0 ? "  " + "-".repeat(85) : "");
  for (const task of tasks) {
    const id = (task.id || "").padEnd(35);
    const diff = (task.difficulty || "").padEnd(10);
    const cat = (task.category || "").padEnd(18);
    const dept = task.expected_department || "";
    console.log(`  ${id} | ${diff} | ${cat} | ${dept}`);
  }
  console.log();
}

function loadTaxonomy() {
  const taxPath = path.join(__dirname, "taxonomy.yaml");
  if (!fs.existsSync(taxPath)) return null;
  const content = fs.readFileSync(taxPath, "utf8");
  return yaml.load(content);
}

async function executeTasks(tasks, outDir) {
  fs.mkdirSync(outDir, { recursive: true });

  const results = [];
  for (const task of tasks) {
    console.log(`[benchmark] executing: ${task.id} (${task.category})`);

    // Placeholder: actual execution would submit tasks to the mcp-server
    // via the project API and monitor completion.
    const result = {
      taskId: task.id,
      category: task.category,
      difficulty: task.difficulty,
      status: "pending",
      startedAt: new Date().toISOString(),
      endedAt: null,
      outcome: null,
      failureType: null,
      notes: "Execution not yet implemented - placeholder result",
    };
    results.push(result);
  }

  const outPath = path.join(outDir, `run-${Date.now()}.json`);
  fs.writeFileSync(outPath, JSON.stringify(results, null, 2) + "\n");
  console.log(`[benchmark] results written to: ${outPath}`);
  return results;
}

async function main() {
  const args = parseArgs(process.argv);

  if (args.help) {
    usage();
    process.exit(0);
  }

  const tasksetDir = args.taskset || path.join(__dirname, "tasks");
  const outDir = args["out-dir"] || path.join(__dirname, "results");

  const tasks = loadYamlTasks(tasksetDir);
  if (tasks.length === 0) {
    console.error("No YAML tasks found in:", tasksetDir);
    process.exit(1);
  }

  // Apply category filter if specified
  const filtered = args.filter
    ? tasks.filter((t) => t.category === args.filter)
    : tasks;

  if (filtered.length === 0) {
    console.error(`No tasks match filter: ${args.filter}`);
    process.exit(1);
  }

  printTaskSummary(filtered);

  // Load taxonomy for reference
  const taxonomy = loadTaxonomy();
  if (taxonomy) {
    const types = Object.keys(taxonomy.failure_types || {});
    console.log(`[benchmark] taxonomy loaded: ${types.length} failure types\n`);
  }

  if (args["dry-run"]) {
    console.log("[benchmark] dry-run mode - skipping execution");
    return;
  }

  await executeTasks(filtered, outDir);
}

main().catch((err) => {
  console.error(`[benchmark] failed: ${err.message || err}`);
  process.exit(1);
});
