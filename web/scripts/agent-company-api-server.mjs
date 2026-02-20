#!/usr/bin/env node

import { spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync } from "node:fs";
import { readFile } from "node:fs/promises";
import { createServer } from "node:http";
import path from "node:path";
import process from "node:process";
import { fileURLToPath } from "node:url";

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const WEB_ROOT = path.resolve(__dirname, "..");
const RUNTIME_SCRIPT_PATH = path.resolve(__dirname, "./agent-company-runtime.mjs");

const HOST = process.env.AGENT_COMPANY_API_HOST ?? "127.0.0.1";
const PORT = Number(process.env.AGENT_COMPANY_API_PORT ?? "4070");
const WS_RUNTIME_PATH = "/ws/runtime";
const WS_GUID = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";
const WS_SNAPSHOT_INTERVAL_MS = Number(
  process.env.AGENT_COMPANY_WS_SNAPSHOT_INTERVAL_MS ?? "1000",
);

const CORS_HEADERS = {
  "Access-Control-Allow-Origin": "*",
  "Access-Control-Allow-Methods": "GET,POST,OPTIONS",
  "Access-Control-Allow-Headers": "Content-Type",
};

/** @type {null | {
 *   child: import('node:child_process').ChildProcessWithoutNullStreams,
 *   workdir: string,
 *   stdout: string[],
 *   stderr: string[],
 *   startedAt: string,
 *   exitCode: number | null,
 *   signal: NodeJS.Signals | null,
 * }}
 */
let runner = null;

/** @type {Set<{ socket: import("node:net").Socket, workdir: string | null, buffer: Buffer }>} */
const wsClients = new Set();

function json(res, statusCode, body) {
  res.writeHead(statusCode, {
    "Content-Type": "application/json; charset=utf-8",
    ...CORS_HEADERS,
  });
  res.end(`${JSON.stringify(body)}\n`);
}

function encodeWebSocketFrame(opcode, payload = Buffer.alloc(0)) {
  const payloadLength = payload.length;

  if (payloadLength < 126) {
    const header = Buffer.alloc(2);
    header[0] = 0x80 | opcode;
    header[1] = payloadLength;
    return Buffer.concat([header, payload]);
  }

  if (payloadLength < 65_536) {
    const header = Buffer.alloc(4);
    header[0] = 0x80 | opcode;
    header[1] = 126;
    header.writeUInt16BE(payloadLength, 2);
    return Buffer.concat([header, payload]);
  }

  const header = Buffer.alloc(10);
  header[0] = 0x80 | opcode;
  header[1] = 127;
  header.writeBigUInt64BE(BigInt(payloadLength), 2);
  return Buffer.concat([header, payload]);
}

function sendWs(client, payload) {
  if (client.socket.destroyed || !client.socket.writable) {
    return;
  }

  const encoded = encodeWebSocketFrame(0x1, Buffer.from(JSON.stringify(payload), "utf8"));
  client.socket.write(encoded);
}

function closeWsClient(client, code = 1000, reason = "") {
  if (!wsClients.has(client)) {
    return;
  }

  const reasonBuffer = Buffer.from(reason, "utf8");
  const payload = Buffer.alloc(2 + reasonBuffer.length);
  payload.writeUInt16BE(code, 0);
  reasonBuffer.copy(payload, 2);

  try {
    client.socket.write(encodeWebSocketFrame(0x8, payload));
  } catch {
    // no-op
  }

  try {
    client.socket.end();
  } catch {
    // no-op
  }

  wsClients.delete(client);
}

function removeWsClient(client) {
  if (!wsClients.has(client)) {
    return;
  }

  wsClients.delete(client);
}

function decodeWebSocketFrames(buffer) {
  /** @type {string[]} */
  const texts = [];
  /** @type {Buffer[]} */
  const pings = [];
  let shouldClose = false;

  let offset = 0;
  while (offset + 2 <= buffer.length) {
    const firstByte = buffer[offset];
    const secondByte = buffer[offset + 1];

    const opcode = firstByte & 0x0f;
    const masked = (secondByte & 0x80) !== 0;

    let payloadLength = secondByte & 0x7f;
    let headerLength = 2;

    if (payloadLength === 126) {
      if (offset + 4 > buffer.length) {
        break;
      }

      payloadLength = buffer.readUInt16BE(offset + 2);
      headerLength = 4;
    } else if (payloadLength === 127) {
      if (offset + 10 > buffer.length) {
        break;
      }

      const bigLength = buffer.readBigUInt64BE(offset + 2);
      if (bigLength > BigInt(Number.MAX_SAFE_INTEGER)) {
        throw new Error("WebSocket payload가 너무 큽니다.");
      }

      payloadLength = Number(bigLength);
      headerLength = 10;
    }

    const maskLength = masked ? 4 : 0;
    const frameLength = headerLength + maskLength + payloadLength;

    if (offset + frameLength > buffer.length) {
      break;
    }

    const maskOffset = offset + headerLength;
    const payloadOffset = maskOffset + maskLength;

    let payload = buffer.subarray(payloadOffset, payloadOffset + payloadLength);

    if (masked) {
      const mask = buffer.subarray(maskOffset, maskOffset + 4);
      const unmasked = Buffer.alloc(payloadLength);

      for (let i = 0; i < payloadLength; i += 1) {
        unmasked[i] = payload[i] ^ mask[i % 4];
      }

      payload = unmasked;
    }

    if (opcode === 0x1) {
      texts.push(payload.toString("utf8"));
    } else if (opcode === 0x8) {
      shouldClose = true;
    } else if (opcode === 0x9) {
      pings.push(payload);
    }

    offset += frameLength;
  }

  return {
    texts,
    pings,
    shouldClose,
    remaining: buffer.subarray(offset),
  };
}

async function readRequestBody(req) {
  return await new Promise((resolve, reject) => {
    let raw = "";

    req.on("data", (chunk) => {
      raw += chunk;
      if (raw.length > 1_000_000) {
        reject(new Error("요청 본문이 너무 큽니다."));
      }
    });

    req.on("end", () => {
      if (!raw.trim()) {
        resolve({});
        return;
      }

      try {
        resolve(JSON.parse(raw));
      } catch {
        reject(new Error("JSON 형식이 올바르지 않습니다."));
      }
    });

    req.on("error", reject);
  });
}

function resolveWorkdir(raw) {
  if (typeof raw !== "string" || raw.trim().length === 0) {
    throw new Error("workdir는 비어있지 않은 문자열이어야 합니다.");
  }

  return path.resolve(raw.trim());
}

function resolveOptionalWorkdir(raw) {
  if (typeof raw !== "string") {
    return null;
  }

  const trimmed = raw.trim();
  if (!trimmed) {
    return null;
  }

  return resolveWorkdir(trimmed);
}

function getPaths(workdir) {
  const base = path.join(workdir, ".agentCompany");

  return {
    base,
    runtime: path.join(base, "state", "runtime.json"),
    live: path.join(base, "state", "live.json"),
    events: path.join(base, "logs", "events.ndjson"),
  };
}

async function safeReadJson(filePath) {
  if (!existsSync(filePath)) {
    return null;
  }

  try {
    const raw = await readFile(filePath, "utf8");
    return JSON.parse(raw);
  } catch {
    return null;
  }
}

async function readEventTail(filePath, limit = 30) {
  if (!existsSync(filePath)) {
    return [];
  }

  const raw = await readFile(filePath, "utf8");
  const lines = raw
    .split("\n")
    .map((line) => line.trim())
    .filter(Boolean)
    .slice(-limit);

  return lines
    .map((line) => {
      try {
        return JSON.parse(line);
      } catch {
        return null;
      }
    })
    .filter(Boolean);
}

async function runRuntimeCommand(args) {
  return await new Promise((resolve, reject) => {
    const child = spawn(process.execPath, [RUNTIME_SCRIPT_PATH, ...args], {
      cwd: WEB_ROOT,
      env: process.env,
      stdio: ["ignore", "pipe", "pipe"],
    });

    let stdout = "";
    let stderr = "";

    child.stdout.on("data", (chunk) => {
      stdout += chunk.toString();
    });

    child.stderr.on("data", (chunk) => {
      stderr += chunk.toString();
    });

    child.on("error", reject);

    child.on("close", (code, signal) => {
      if (code === 0) {
        resolve({ code, signal, stdout, stderr });
        return;
      }

      reject(
        new Error(
          `runtime command failed: code=${String(code)} signal=${String(signal)} stderr=${stderr}`,
        ),
      );
    });
  });
}

function pushLine(buffer, line) {
  const trimmed = line.trim();
  if (!trimmed) {
    return;
  }

  buffer.unshift(trimmed);
  buffer.splice(80);
}

async function sendRuntimeSnapshotToClient(client, workdir) {
  try {
    const payload = await buildSnapshot(workdir);
    sendWs(client, {
      type: "runtime:snapshot",
      payload,
    });
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    sendWs(client, {
      type: "runtime:error",
      payload: {
        message,
      },
    });
  }
}

async function broadcastRuntimeSnapshot(workdir) {
  if (!workdir) {
    return;
  }

  const tasks = [];

  for (const client of wsClients) {
    if (client.workdir !== workdir) {
      continue;
    }

    tasks.push(sendRuntimeSnapshotToClient(client, workdir));
  }

  await Promise.all(tasks);
}

function broadcastRuntimeLog(workdir, stream, line) {
  if (!workdir) {
    return;
  }

  const payload = {
    workdir,
    stream,
    line,
    timestamp: new Date().toISOString(),
  };

  for (const client of wsClients) {
    if (client.workdir !== workdir) {
      continue;
    }

    sendWs(client, {
      type: "runtime:log",
      payload,
    });
  }
}

function getTrackedWorkdirs() {
  const workdirs = new Set();

  if (runner?.workdir) {
    workdirs.add(runner.workdir);
  }

  for (const client of wsClients) {
    if (!client.workdir) {
      continue;
    }

    workdirs.add(client.workdir);
  }

  return Array.from(workdirs);
}

function attachProcessLogs(currentRunner) {
  const { child } = currentRunner;

  child.stdout.on("data", (chunk) => {
    const lines = chunk.toString().split("\n");
    let hasLine = false;

    lines.forEach((line) => {
      pushLine(currentRunner.stdout, line);
      if (!line.trim()) {
        return;
      }

      hasLine = true;
      broadcastRuntimeLog(currentRunner.workdir, "stdout", line.trim());
    });

    if (hasLine) {
      void broadcastRuntimeSnapshot(currentRunner.workdir);
    }
  });

  child.stderr.on("data", (chunk) => {
    const lines = chunk.toString().split("\n");
    lines.forEach((line) => {
      pushLine(currentRunner.stderr, line);
      if (!line.trim()) {
        return;
      }

      broadcastRuntimeLog(currentRunner.workdir, "stderr", line.trim());
    });
  });

  child.on("close", (code, signal) => {
    currentRunner.exitCode = code;
    currentRunner.signal = signal;
    void broadcastRuntimeSnapshot(currentRunner.workdir);
  });
}

function isRunnerActive() {
  if (!runner) {
    return false;
  }

  return runner.exitCode === null && !runner.child.killed;
}

async function startRunner(workdir) {
  if (isRunnerActive() && runner && runner.workdir === workdir) {
    return;
  }

  if (isRunnerActive()) {
    await stopRunner();
  }

  const child = spawn(
    process.execPath,
    [RUNTIME_SCRIPT_PATH, "run", "--workdir", workdir],
    {
      cwd: WEB_ROOT,
      env: process.env,
      stdio: ["ignore", "pipe", "pipe"],
    },
  );

  runner = {
    child,
    workdir,
    stdout: [],
    stderr: [],
    startedAt: new Date().toISOString(),
    exitCode: null,
    signal: null,
  };

  attachProcessLogs(runner);
  await broadcastRuntimeSnapshot(workdir);
}

async function stopRunner() {
  if (!runner || !isRunnerActive()) {
    return;
  }

  const stoppedWorkdir = runner.workdir;

  await new Promise((resolve) => {
    const timeoutId = setTimeout(() => {
      if (runner && isRunnerActive()) {
        runner.child.kill("SIGKILL");
      }
      resolve(undefined);
    }, 3000);

    runner.child.once("close", () => {
      clearTimeout(timeoutId);
      resolve(undefined);
    });

    runner.child.kill("SIGINT");
  });

  await broadcastRuntimeSnapshot(stoppedWorkdir);
}

async function buildSnapshot(workdir) {
  const paths = getPaths(workdir);
  const runtimeState = await safeReadJson(paths.runtime);
  const liveState = await safeReadJson(paths.live);
  const events = await readEventTail(paths.events);

  return {
    workdir,
    initialized: existsSync(paths.base),
    isRunning: Boolean(runner && runner.workdir === workdir && isRunnerActive()),
    runtimeState,
    liveState,
    events,
    stdout: runner && runner.workdir === workdir ? runner.stdout : [],
    stderr: runner && runner.workdir === workdir ? runner.stderr : [],
  };
}

async function handleInit(workdir) {
  await runRuntimeCommand(["init", "--workdir", workdir]);
  return await buildSnapshot(workdir);
}

function resolveStatusWorkdir(url) {
  const fromQuery = url.searchParams.get("workdir");
  if (fromQuery) {
    return resolveWorkdir(fromQuery);
  }

  if (runner?.workdir) {
    return runner.workdir;
  }

  throw new Error("workdir를 지정해 주세요.");
}

async function requestHandler(req, res) {
  if (!req.url || !req.method) {
    json(res, 400, { error: "잘못된 요청입니다." });
    return;
  }

  if (req.method === "OPTIONS") {
    res.writeHead(204, CORS_HEADERS);
    res.end();
    return;
  }

  const url = new URL(req.url, `http://${HOST}:${PORT}`);

  try {
    if (req.method === "GET" && url.pathname === "/api/runtime/health") {
      json(res, 200, { ok: true, now: new Date().toISOString() });
      return;
    }

    if (req.method === "GET" && url.pathname === "/api/runtime/status") {
      const workdir = resolveStatusWorkdir(url);
      const snapshot = await buildSnapshot(workdir);
      json(res, 200, snapshot);
      return;
    }

    if (req.method === "POST" && url.pathname === "/api/runtime/init") {
      const body = await readRequestBody(req);
      const workdir = resolveWorkdir(body.workdir);
      const snapshot = await handleInit(workdir);
      json(res, 200, snapshot);
      void broadcastRuntimeSnapshot(workdir);
      return;
    }

    if (req.method === "POST" && url.pathname === "/api/runtime/start") {
      const body = await readRequestBody(req);
      const workdir = resolveWorkdir(body.workdir);

      await handleInit(workdir);
      await startRunner(workdir);

      const snapshot = await buildSnapshot(workdir);
      json(res, 200, snapshot);
      void broadcastRuntimeSnapshot(workdir);
      return;
    }

    if (req.method === "POST" && url.pathname === "/api/runtime/stop") {
      const body = await readRequestBody(req);
      const workdir =
        typeof body.workdir === "string" && body.workdir.trim()
          ? resolveWorkdir(body.workdir)
          : runner?.workdir;

      await stopRunner();

      if (!workdir) {
        json(res, 200, {
          isRunning: false,
          initialized: false,
          runtimeState: null,
          liveState: null,
          events: [],
          stdout: [],
          stderr: [],
          workdir: null,
        });
        return;
      }

      const snapshot = await buildSnapshot(workdir);
      json(res, 200, snapshot);
      void broadcastRuntimeSnapshot(workdir);
      return;
    }

    json(res, 404, { error: "지원하지 않는 경로입니다." });
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    json(res, 500, { error: message });
  }
}

const server = createServer((req, res) => {
  void requestHandler(req, res);
});

function handleWebSocketMessage(client, raw) {
  try {
    const parsed = JSON.parse(raw);
    if (!parsed || parsed.type !== "runtime:subscribe") {
      return;
    }

    const workdir = resolveOptionalWorkdir(parsed.workdir);
    client.workdir = workdir;

    sendWs(client, {
      type: "runtime:subscribed",
      payload: {
        workdir,
      },
    });

    if (workdir) {
      void sendRuntimeSnapshotToClient(client, workdir);
    }
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    sendWs(client, {
      type: "runtime:error",
      payload: {
        message,
      },
    });
  }
}

server.on("upgrade", (request, socket, head) => {
  try {
    const url = new URL(request.url ?? WS_RUNTIME_PATH, `http://${HOST}:${PORT}`);

    if (url.pathname !== WS_RUNTIME_PATH) {
      socket.destroy();
      return;
    }

    const key = request.headers["sec-websocket-key"];
    const upgrade = request.headers.upgrade;

    if (typeof key !== "string" || typeof upgrade !== "string") {
      socket.destroy();
      return;
    }

    if (upgrade.toLowerCase() !== "websocket") {
      socket.destroy();
      return;
    }

    const accept = createHash("sha1")
      .update(`${key}${WS_GUID}`)
      .digest("base64");

    socket.write(
      [
        "HTTP/1.1 101 Switching Protocols",
        "Upgrade: websocket",
        "Connection: Upgrade",
        `Sec-WebSocket-Accept: ${accept}`,
        "",
        "",
      ].join("\r\n"),
    );

    const client = {
      socket,
      workdir: resolveOptionalWorkdir(url.searchParams.get("workdir")),
      buffer: Buffer.alloc(0),
    };

    wsClients.add(client);

    sendWs(client, {
      type: "runtime:connected",
      payload: {
        workdir: client.workdir,
      },
    });

    if (client.workdir) {
      void sendRuntimeSnapshotToClient(client, client.workdir);
    }

    if (head && head.length > 0) {
      client.buffer = Buffer.concat([client.buffer, head]);
    }

    socket.on("data", (chunk) => {
      try {
        client.buffer = Buffer.concat([client.buffer, chunk]);
        const decoded = decodeWebSocketFrames(client.buffer);

        client.buffer = decoded.remaining;

        decoded.pings.forEach((pingPayload) => {
          if (!socket.destroyed && socket.writable) {
            socket.write(encodeWebSocketFrame(0x0a, pingPayload));
          }
        });

        decoded.texts.forEach((text) => {
          handleWebSocketMessage(client, text);
        });

        if (decoded.shouldClose) {
          closeWsClient(client, 1000, "normal close");
        }
      } catch {
        closeWsClient(client, 1002, "protocol error");
      }
    });

    socket.on("close", () => {
      removeWsClient(client);
    });

    socket.on("end", () => {
      removeWsClient(client);
    });

    socket.on("error", () => {
      removeWsClient(client);
    });
  } catch {
    socket.destroy();
  }
});

const wsSnapshotInterval = setInterval(() => {
  const workdirs = getTrackedWorkdirs();
  workdirs.forEach((workdir) => {
    void broadcastRuntimeSnapshot(workdir);
  });
}, WS_SNAPSHOT_INTERVAL_MS);

server.listen(PORT, HOST, () => {
  // eslint-disable-next-line no-console
  console.log(`[agent-company-api] listening on http://${HOST}:${PORT}`);
  // eslint-disable-next-line no-console
  console.log(`[agent-company-api] websocket on ws://${HOST}:${PORT}${WS_RUNTIME_PATH}`);
});

async function shutdown(reason) {
  clearInterval(wsSnapshotInterval);

  for (const client of wsClients) {
    closeWsClient(client, 1001, "server shutting down");
  }

  wsClients.clear();

  await stopRunner();
  server.close(() => {
    // eslint-disable-next-line no-console
    console.log(`[agent-company-api] stopped (${reason})`);
    process.exit(0);
  });
}

process.on("SIGINT", () => {
  void shutdown("SIGINT");
});

process.on("SIGTERM", () => {
  void shutdown("SIGTERM");
});
