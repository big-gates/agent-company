#!/usr/bin/env node
/**
 * Agent Company Runtime helper for npm scripts.
 *
 * Usage (from web/ or via npm scripts):
 *   node scripts/agent-company-runtime.mjs init   -- initialize default workdir via API
 *   node scripts/agent-company-runtime.mjs run    -- start mcp-server + web dev server
 */

import { execFileSync, spawn } from "node:child_process";
import { existsSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const __dirname = dirname(fileURLToPath(import.meta.url));
const ROOT_DIR = resolve(__dirname, "../..");
const MCP_SERVER_DIR = resolve(ROOT_DIR, "mcp-server");

const API_HOST = process.env.AGENT_COMPANY_API_HOST ?? "127.0.0.1";
const API_PORT = process.env.AGENT_COMPANY_API_PORT ?? "4070";
const API_BASE = `http://${API_HOST}:${API_PORT}`;

// Default workdir is the project root (where knowledge-base/ lives)
const DEFAULT_WORKDIR =
  process.env.AGENT_COMPANY_DEFAULT_WORKDIR ?? ROOT_DIR;

const COMMAND = process.argv[2];

async function waitForServer(timeoutMs = 15_000) {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    try {
      const res = await fetch(`${API_BASE}/api/runtime/health`);
      if (res.ok) return true;
    } catch {
      // not yet ready
    }
    await new Promise((r) => setTimeout(r, 300));
  }
  return false;
}

async function initWorkdir(workdir = DEFAULT_WORKDIR) {
  console.log(`[init] Initializing workdir: ${workdir}`);
  const res = await fetch(`${API_BASE}/api/runtime/workdir`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ workdir, reset: false }),
  });
  if (!res.ok) {
    const text = await res.text();
    throw new Error(`Workdir init failed (${res.status}): ${text}`);
  }
  const data = await res.json();
  console.log("[init] Workdir initialized:", workdir);
  return data;
}

async function cmdInit() {
  console.log("[init] Checking mcp-server …");
  const ready = await waitForServer(5_000);
  if (!ready) {
    console.error(
      `[init] mcp-server not reachable at ${API_BASE}. Start it first with:\n` +
        `  npm run company:run   (from web/)\n` +
        `  OR: cd mcp-server && cargo run -- --with-web`
    );
    process.exit(1);
  }

  await initWorkdir();
  console.log("[init] Done. Open the dashboard at:", API_BASE);
}

function cmdRun() {
  // Check for release binary first (packaged distribution)
  const releaseBin = resolve(ROOT_DIR, "mcp-server/target/release/mcp-server");
  const debugBin = resolve(ROOT_DIR, "mcp-server/target/debug/mcp-server");

  const env = {
    ...process.env,
    AGENT_COMPANY_API_HOST: API_HOST,
    AGENT_COMPANY_API_PORT: API_PORT,
    AGENT_COMPANY_GUIDELINE_PATH: resolve(ROOT_DIR, "AGENTS.md"),
    AGENT_COMPANY_RAG_ENGINE_ROOT: resolve(ROOT_DIR, "rag-engine"),
    AGENT_COMPANY_RAG_REINDEX_ON_INIT: "true",
  };

  if (existsSync(releaseBin)) {
    console.log("[run] Starting mcp-server (release binary) + web dev server");
    const child = spawn(releaseBin, ["--with-web"], {
      cwd: MCP_SERVER_DIR,
      env,
      stdio: "inherit",
    });
    child.on("exit", (code) => process.exit(code ?? 0));
    return;
  }

  if (existsSync(debugBin)) {
    console.log("[run] Starting mcp-server (debug binary) + web dev server");
    const child = spawn(debugBin, ["--with-web"], {
      cwd: MCP_SERVER_DIR,
      env,
      stdio: "inherit",
    });
    child.on("exit", (code) => process.exit(code ?? 0));
    return;
  }

  // Fall back to cargo run
  console.log(
    "[run] No pre-built binary found. Building and starting via cargo …"
  );
  const child = spawn(
    "cargo",
    ["run", "--manifest-path", resolve(MCP_SERVER_DIR, "Cargo.toml"), "--", "--with-web"],
    {
      cwd: MCP_SERVER_DIR,
      env,
      stdio: "inherit",
    }
  );
  child.on("exit", (code) => process.exit(code ?? 0));
}

switch (COMMAND) {
  case "init":
    cmdInit().catch((err) => {
      console.error("[init] Error:", err.message);
      process.exit(1);
    });
    break;

  case "run":
    cmdRun();
    break;

  default:
    console.error(
      `Unknown command: ${COMMAND}\nUsage: node scripts/agent-company-runtime.mjs <init|run>`
    );
    process.exit(1);
}
