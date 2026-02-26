#!/usr/bin/env node
import fs from "node:fs";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);

function usage() {
  console.error(
    [
      "usage:",
      "  node tools/metrics/run-benchmark-ab.mjs \\",
      "    --taskset tools/metrics/benchmark-taskset.template.json \\",
      "    --baseline-config /path/baseline.variant.json \\",
      "    --candidate-config /path/candidate.variant.json \\",
      "    [--repeats 3] [--poll-ms 4000] [--default-timeout-sec 1800] \\",
      "    [--reset-mode hard] [--out-dir /tmp/benchmark-runs]",
    ].join("\n"),
  );
}

function parseArgs(argv) {
  const parsed = {};
  for (let index = 2; index < argv.length; index += 1) {
    const token = argv[index];
    if (!token.startsWith("--")) {
      continue;
    }
    const key = token.slice(2);
    const value = argv[index + 1];
    if (!value || value.startsWith("--")) {
      parsed[key] = "true";
      continue;
    }
    parsed[key] = value;
    index += 1;
  }
  return parsed;
}

function readJson(filePath) {
  const resolved = path.resolve(filePath);
  if (!fs.existsSync(resolved)) {
    throw new Error(`file not found: ${resolved}`);
  }
  return JSON.parse(fs.readFileSync(resolved, "utf8"));
}

function ensureDir(targetDir) {
  fs.mkdirSync(targetDir, { recursive: true });
}

function sleep(ms) {
  return new Promise((resolve) => setTimeout(resolve, ms));
}

function toISODateAfterHours(hours) {
  return new Date(Date.now() + hours * 60 * 60 * 1000).toISOString();
}

async function requestRuntime(baseUrl, pathName, init) {
  const endpoint = `${baseUrl.replace(/\/+$/, "")}${pathName}`;
  const headers = new Headers(init?.headers ?? {});
  if (!headers.has("Content-Type")) {
    headers.set("Content-Type", "application/json");
  }
  const response = await fetch(endpoint, {
    ...init,
    headers,
  });

  const raw = await response.text();
  let payload = null;
  if (raw.trim()) {
    try {
      payload = JSON.parse(raw);
    } catch {
      payload = raw;
    }
  }

  if (!response.ok) {
    const message =
      payload && typeof payload === "object" && typeof payload.message === "string"
        ? payload.message
        : `${response.status} ${response.statusText}`;
    throw new Error(`runtime api error (${pathName}): ${message}`);
  }

  return payload;
}

function benchmarkHeaders(variant) {
  return {
    "x-agent-company-user-id": variant.userId || "benchmark-ceo",
    "x-agent-company-user-role": "ceo",
  };
}

function parseChangedPathsFromGitStatus(workdir) {
  const result = spawnSync("git", ["-C", workdir, "status", "--porcelain"], {
    encoding: "utf8",
  });
  if (result.status !== 0) {
    return [];
  }

  const lines = String(result.stdout || "")
    .split("\n")
    .map((line) => line.trimEnd())
    .filter(Boolean);

  const paths = [];
  for (const line of lines) {
    const normalized = line.trim();
    if (!normalized) {
      continue;
    }
    const body = normalized.slice(3).trim();
    if (!body) {
      continue;
    }
    if (body.includes(" -> ")) {
      const [, toPath] = body.split(" -> ");
      if (toPath && toPath.trim()) {
        paths.push(toPath.trim());
      }
      continue;
    }
    paths.push(body);
  }

  return [...new Set(paths)].sort();
}

function normalizeRunOutcome(result) {
  if (result.outcome === "success") {
    return "success";
  }
  if (result.outcome === "blocked") {
    return "blocked";
  }
  if (result.outcome === "timeout") {
    return "timeout";
  }
  return "failed";
}

function summarizeRuns(runs) {
  if (runs.length === 0) {
    return {
      runs: 0,
      successRate: 0,
      firstPassSuccessRate: 0,
      medianTimeToGreenSec: null,
      blockedRate: 0,
      avgManualInterventionsPerRun: 0,
    };
  }

  const successful = runs.filter((run) => run.outcome === "success");
  const firstPass = runs.filter((run) => run.outcome === "success" && run.firstPassSuccess);
  const blocked = runs.filter((run) => run.outcome === "blocked");
  const durations = successful
    .map((run) => (typeof run.timeToGreenSec === "number" ? run.timeToGreenSec : null))
    .filter((value) => value !== null)
    .sort((a, b) => a - b);
  const median =
    durations.length === 0
      ? null
      : durations.length % 2 === 1
        ? durations[Math.floor(durations.length / 2)]
        : (durations[durations.length / 2 - 1] + durations[durations.length / 2]) / 2;
  const manualInterventions = runs.reduce(
    (sum, run) => sum + (run.manualInterventions || 0),
    0,
  );

  return {
    runs: runs.length,
    successRate: successful.length / runs.length,
    firstPassSuccessRate: firstPass.length / runs.length,
    medianTimeToGreenSec: median,
    blockedRate: blocked.length / runs.length,
    avgManualInterventionsPerRun: manualInterventions / runs.length,
  };
}

async function ensureDirectiveAutoApprove(variant, enabled) {
  const current = await requestRuntime(variant.apiBaseUrl, "/api/runtime/settings");
  const previousValue = !!current?.execution?.directiveAutoApprove;
  if (previousValue === enabled) {
    return previousValue;
  }

  await requestRuntime(variant.apiBaseUrl, "/api/runtime/settings", {
    method: "POST",
    body: JSON.stringify({
      workdir: current?.workdir ?? variant.workdir,
      workdirs: Array.isArray(current?.workdirs) ? current.workdirs : [variant.workdir],
      execution: {
        cliTimeoutMs: current?.execution?.cliTimeoutMs,
        baseBranch: current?.execution?.baseBranch,
        directiveAutoApprove: enabled,
        codexExtraArgs: current?.execution?.codexExtraArgs,
        claudeExtraArgs: current?.execution?.claudeExtraArgs,
        geminiExtraArgs: current?.execution?.geminiExtraArgs,
      },
    }),
  });
  return previousValue;
}

async function preflightVariant(variant) {
  await requestRuntime(variant.apiBaseUrl, "/api/runtime/init", {
    method: "POST",
    body: JSON.stringify({
      workdir: variant.workdir,
      resetMode: "none",
    }),
  });

  const orgChart = await requestRuntime(
    variant.apiBaseUrl,
    `/api/runtime/org-chart?workdir=${encodeURIComponent(variant.workdir)}`,
  );
  const hasChief = Array.isArray(orgChart?.nodes)
    ? orgChart.nodes.some((node) => String(node?.orgLevel || "") === "chief")
    : false;
  if (!hasChief) {
    throw new Error(
      `[${variant.name}] chief agent not found. create at least one chief before benchmark`,
    );
  }
}

async function collectMetricsEvents(variant) {
  const metrics = await requestRuntime(
    variant.apiBaseUrl,
    `/api/runtime/metrics?workdir=${encodeURIComponent(variant.workdir)}&limit=2000`,
  );
  return Array.isArray(metrics?.events) ? metrics.events : [];
}

function filterRunEvents(allEvents, directiveId, workIds, startedAt, endedAt) {
  const workIdSet = new Set(workIds);
  return allEvents.filter((event) => {
    const eventDirective = typeof event.directiveId === "string" ? event.directiveId : null;
    const eventWorkId = typeof event.workId === "string" ? event.workId : null;
    const eventTs = typeof event.timestamp === "string" ? Date.parse(event.timestamp) : NaN;

    if (eventDirective && eventDirective === directiveId) {
      return true;
    }
    if (eventWorkId && workIdSet.has(eventWorkId)) {
      return true;
    }
    if (Number.isFinite(eventTs) && eventTs >= startedAt - 1000 && eventTs <= endedAt + 1000) {
      const eventType = String(event.eventType || "");
      return (
        eventType.startsWith("stage.execution.") ||
        eventType.startsWith("approval.") ||
        eventType.startsWith("task.readjustment")
      );
    }
    return false;
  });
}

async function waitForDirective(variant, directiveId, timeoutSec, pollMs) {
  const started = Date.now();
  while (Date.now() - started < timeoutSec * 1000) {
    const snapshot = await requestRuntime(
      variant.apiBaseUrl,
      `/api/runtime/status?workdir=${encodeURIComponent(variant.workdir)}`,
    );
    const tasks = Array.isArray(snapshot?.tasks)
      ? snapshot.tasks.filter((task) => task.directiveId === directiveId)
      : [];
    if (tasks.length > 0) {
      const statuses = tasks.map((task) => String(task.status || "").toLowerCase());
      if (statuses.every((status) => status === "done")) {
        return { finished: true, outcome: "success", snapshot, tasks };
      }
      if (statuses.some((status) => status === "blocked")) {
        return { finished: true, outcome: "blocked", snapshot, tasks };
      }
    }
    await sleep(pollMs);
  }
  const snapshot = await requestRuntime(
    variant.apiBaseUrl,
    `/api/runtime/status?workdir=${encodeURIComponent(variant.workdir)}`,
  );
  const tasks = Array.isArray(snapshot?.tasks)
    ? snapshot.tasks.filter((task) => task.directiveId === directiveId)
    : [];
  return { finished: false, outcome: "timeout", snapshot, tasks };
}

async function runSingleBenchmarkTask(variant, task, runContext) {
  const timeoutSec = Number(task.timeoutSec || runContext.defaultTimeoutSec);
  const startedAt = Date.now();
  const startedAtIso = new Date(startedAt).toISOString();
  const runLabel = `${variant.name}/${task.id}/r${runContext.repeatIndex}`;

  if (runContext.resetMode !== "none") {
    await requestRuntime(variant.apiBaseUrl, "/api/runtime/init", {
      method: "POST",
      body: JSON.stringify({
        workdir: variant.workdir,
        resetMode: runContext.resetMode,
      }),
    });
  }

  let submitResponse;
  try {
    submitResponse = await requestRuntime(
      variant.apiBaseUrl,
      "/api/runtime/directives",
      {
        method: "POST",
        headers: benchmarkHeaders(variant),
        body: JSON.stringify({
          workdir: variant.workdir,
          instruction: task.instruction,
          priority: task.priority || variant.priority || "high",
          operatingMode: task.operatingMode || variant.operatingMode || "governed",
          riskLevel: task.riskLevel || variant.riskLevel || "low",
          dueBy: toISODateAfterHours(24),
        }),
      },
    );
  } catch (error) {
    return {
      runLabel,
      taskId: task.id,
      category: task.category,
      outcome: "failed",
      failureReason: String(error.message || error),
      directiveId: null,
      workIds: [],
      startedAt: startedAtIso,
      endedAt: new Date().toISOString(),
      timeToGreenSec: null,
      firstPassSuccess: false,
      blockedReasons: [],
      manualInterventions: 0,
      changedPaths: [],
      runEvents: [],
    };
  }

  const directiveId = submitResponse.directiveId;
  const completion = await waitForDirective(
    variant,
    directiveId,
    timeoutSec,
    runContext.pollMs,
  );
  const endedAt = Date.now();
  const endedAtIso = new Date(endedAt).toISOString();

  const workIds = completion.tasks.map((taskItem) => String(taskItem.workId));
  const allEvents = await collectMetricsEvents(variant);
  const runEvents = filterRunEvents(allEvents, directiveId, workIds, startedAt, endedAt);
  const blockedReasons = runEvents
    .filter((event) =>
      ["stage.execution.blocked", "approval.blocked"].includes(String(event.eventType || "")),
    )
    .map((event) => String(event.reason || "unknown"))
    .filter((value) => value.trim().length > 0);
  const hadReadjustment =
    runEvents.some((event) => String(event.eventType || "") === "task.readjustment.created") ||
    workIds.some((workId) => workId.includes("-readjust-"));
  const manualInterventions = runEvents.filter((event) => {
    if (String(event.eventType || "") !== "approval.user-confirmed") {
      return false;
    }
    const note = String(event.note || "").toLowerCase();
    return !note.includes("directive auto cycle");
  }).length;

  const changedPaths = parseChangedPathsFromGitStatus(variant.workdir);
  const firstPassSuccess =
    completion.outcome === "success" &&
    blockedReasons.length === 0 &&
    !hadReadjustment;

  return {
    runLabel,
    taskId: task.id,
    category: task.category,
    outcome: normalizeRunOutcome(completion),
    failureReason:
      completion.outcome === "timeout"
        ? `timeout(${timeoutSec}s)`
        : completion.outcome === "blocked"
          ? blockedReasons[0] || "blocked"
          : null,
    directiveId,
    workIds,
    startedAt: startedAtIso,
    endedAt: endedAtIso,
    timeToGreenSec:
      completion.outcome === "success" ? Math.max(0, (endedAt - startedAt) / 1000) : null,
    firstPassSuccess,
    blockedReasons: [...new Set(blockedReasons)],
    manualInterventions,
    changedPaths,
    runEvents,
  };
}

async function runVariant(variant, tasks, options, outDir) {
  console.log(`[${variant.name}] preflight...`);
  await preflightVariant(variant);

  const shouldToggleAutoApprove =
    options.setDirectiveAutoApprove && !variant.skipAutoApproveSetting;
  let previousAutoApprove = null;
  if (shouldToggleAutoApprove) {
    previousAutoApprove = await ensureDirectiveAutoApprove(variant, true);
  }

  const runs = [];
  const metricsEvents = [];
  const workChanges = {};

  try {
    for (let repeat = 1; repeat <= options.repeats; repeat += 1) {
      console.log(`[${variant.name}] repeat ${repeat}/${options.repeats}`);
      for (const task of tasks) {
        console.log(`[${variant.name}] run ${task.id} (repeat ${repeat})`);
        const run = await runSingleBenchmarkTask(variant, task, {
          repeatIndex: repeat,
          resetMode: options.resetMode,
          defaultTimeoutSec: options.defaultTimeoutSec,
          pollMs: options.pollMs,
        });
        runs.push(run);
        for (const event of run.runEvents) {
          metricsEvents.push(event);
        }
        for (const workId of run.workIds) {
          workChanges[workId] = run.changedPaths;
        }
      }
    }
  } finally {
    if (shouldToggleAutoApprove && previousAutoApprove !== null) {
      await ensureDirectiveAutoApprove(variant, previousAutoApprove);
    }
  }

  const uniqueEvents = [];
  const seen = new Set();
  for (const event of metricsEvents) {
    const key = JSON.stringify([
      event.eventType || "",
      event.timestamp || "",
      event.workId || "",
      event.directiveId || "",
      event.reason || "",
    ]);
    if (seen.has(key)) {
      continue;
    }
    seen.add(key);
    uniqueEvents.push(event);
  }

  const summary = summarizeRuns(runs);
  const variantPrefix = path.join(outDir, variant.name);
  fs.writeFileSync(`${variantPrefix}-run-results.json`, `${JSON.stringify(runs, null, 2)}\n`);
  fs.writeFileSync(`${variantPrefix}-summary.json`, `${JSON.stringify(summary, null, 2)}\n`);
  fs.writeFileSync(`${variantPrefix}-work-changes.json`, `${JSON.stringify(workChanges, null, 2)}\n`);
  fs.writeFileSync(
    `${variantPrefix}-metrics.ndjson`,
    `${uniqueEvents.map((event) => JSON.stringify(event)).join("\n")}\n`,
  );

  return {
    runs,
    summary,
    metricsPath: `${variantPrefix}-metrics.ndjson`,
    changesPath: `${variantPrefix}-work-changes.json`,
    runResultsPath: `${variantPrefix}-run-results.json`,
    summaryPath: `${variantPrefix}-summary.json`,
  };
}

function runAggregate(outDir, baselineArtifacts, candidateArtifacts) {
  const aggregateScript = path.join(__dirname, "benchmark-ab-kpi.mjs");
  const outPath = path.join(outDir, "ab-kpi-report.json");
  const command = [
    aggregateScript,
    "--baseline",
    baselineArtifacts.metricsPath,
    "--candidate",
    candidateArtifacts.metricsPath,
    "--baseline-changes",
    baselineArtifacts.changesPath,
    "--candidate-changes",
    candidateArtifacts.changesPath,
    "--out",
    outPath,
  ];

  const child = spawnSync(process.execPath, command, { encoding: "utf8" });
  if (child.status !== 0) {
    throw new Error(
      `aggregate script failed: ${child.stderr || child.stdout || "unknown error"}`,
    );
  }
  return outPath;
}

async function main() {
  const args = parseArgs(process.argv);
  if (!args.taskset || !args["baseline-config"] || !args["candidate-config"]) {
    usage();
    process.exit(1);
  }

  const taskset = readJson(args.taskset);
  const tasks = Array.isArray(taskset.tasks) ? taskset.tasks : [];
  if (tasks.length === 0) {
    throw new Error("taskset.tasks is empty");
  }

  const baseline = readJson(args["baseline-config"]);
  const candidate = readJson(args["candidate-config"]);
  if (!baseline.apiBaseUrl || !baseline.workdir) {
    throw new Error("baseline config requires apiBaseUrl and workdir");
  }
  if (!candidate.apiBaseUrl || !candidate.workdir) {
    throw new Error("candidate config requires apiBaseUrl and workdir");
  }
  baseline.name = baseline.name || "baseline";
  candidate.name = candidate.name || "candidate";

  const repeats = Math.max(1, Number(args.repeats || 3));
  const pollMs = Math.max(500, Number(args["poll-ms"] || 4000));
  const defaultTimeoutSec = Math.max(30, Number(args["default-timeout-sec"] || 1800));
  const resetMode = String(args["reset-mode"] || "hard");
  const setDirectiveAutoApprove = String(args["set-auto-approve"] || "true") !== "false";
  const outDir = path.resolve(
    args["out-dir"] || path.join("/tmp", `benchmark-runs-${Date.now()}`),
  );
  ensureDir(outDir);

  const configSnapshot = {
    generatedAt: new Date().toISOString(),
    args: {
      repeats,
      pollMs,
      defaultTimeoutSec,
      resetMode,
      setDirectiveAutoApprove,
    },
    baseline,
    candidate,
    taskCount: tasks.length,
  };
  fs.writeFileSync(path.join(outDir, "run-config.json"), `${JSON.stringify(configSnapshot, null, 2)}\n`);

  console.log(`[runner] output dir: ${outDir}`);
  const baselineArtifacts = await runVariant(
    baseline,
    tasks,
    { repeats, pollMs, defaultTimeoutSec, resetMode, setDirectiveAutoApprove },
    outDir,
  );
  const candidateArtifacts = await runVariant(
    candidate,
    tasks,
    { repeats, pollMs, defaultTimeoutSec, resetMode, setDirectiveAutoApprove },
    outDir,
  );

  const aggregatePath = runAggregate(outDir, baselineArtifacts, candidateArtifacts);
  console.log(`[runner] done`);
  console.log(`[runner] baseline summary: ${baselineArtifacts.summaryPath}`);
  console.log(`[runner] candidate summary: ${candidateArtifacts.summaryPath}`);
  console.log(`[runner] AB KPI report: ${aggregatePath}`);
}

main().catch((error) => {
  console.error(`[runner] failed: ${error.message || error}`);
  process.exit(1);
});
