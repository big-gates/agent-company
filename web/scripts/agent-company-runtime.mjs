#!/usr/bin/env node

import { existsSync } from "node:fs";
import { mkdir, readFile, writeFile } from "node:fs/promises";
import path from "node:path";
import process from "node:process";
import { fileURLToPath } from "node:url";

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);

const DEFAULT_GUIDELINE_PATH = "/Users/foodtech/agentCompany/docs/AGENTS.md";
const FALLBACK_GUIDELINE_PATH = path.resolve(__dirname, "../../docs/AGENTS.md");
const OPENAI_RESPONSES_URL =
  process.env.AGENT_COMPANY_OPENAI_BASE_URL ?? "https://api.openai.com/v1/responses";
const OPENAI_MODEL = process.env.AGENT_COMPANY_LLM_MODEL ?? "gpt-4.1-mini";
const LLM_TIMEOUT_MS = Number(process.env.AGENT_COMPANY_LLM_TIMEOUT_MS ?? "8000");
const LOOP_INTERVAL_MS = Number(process.env.AGENT_COMPANY_LOOP_INTERVAL_MS ?? "1500");
const ROLE_PROMPT_VERSION = "2026-02-20-r1";

const STAGES = ["PLAN", "WORK", "REVIEW", "COMPOUND"];

const AGENT_BY_STAGE = {
  PLAN: "chief-tech",
  WORK: "implementation-engineer",
  REVIEW: "lead",
  COMPOUND: "chief-integration",
};

const ROLE_BY_AGENT = {
  "chief-tech": "chief",
  "chief-integration": "chief",
  lead: "lead",
  "implementation-engineer": "member",
};

const ROLE_PROMPTS = {
  chief: [
    "당신의 역할은 chief다.",
    "우선순위/리스크/승인 게이트 중심으로 결정한다.",
    "정책 위반 가능성 또는 Plan Drift 신호를 먼저 탐지한다.",
  ].join(" "),
  lead: [
    "당신의 역할은 lead다.",
    "작업 분해, 완료 조건(DoD), 검증 단계 명확화를 책임진다.",
    "모호한 요구는 실행 가능한 작업 단위로 재구성한다.",
  ].join(" "),
  member: [
    "당신의 역할은 member다.",
    "구현 진행/이슈/증빙을 구체적으로 보고한다.",
    "실행 불가 항목은 즉시 차단 사유와 대안을 남긴다.",
  ].join(" "),
};

const STAGE_PROMPTS = {
  PLAN: "핵심 목표와 DoD를 짧게 정렬하고 다음 실행 단계를 제시한다.",
  WORK: "현재 구현 행동과 즉시 수행할 다음 액션을 명시한다.",
  REVIEW: "리스크/회귀 여부를 점검하고 보완이 필요한 포인트를 제시한다.",
  COMPOUND: "결과를 표준 자산으로 축적할 항목을 정리하고 후속 개선 1개를 제안한다.",
};

const SAMPLE_TASKS = [
  {
    workId: "work-frontend-001",
    title: "Agent Registry 생성/편집 흐름 개선",
    dod: ["폼 검증", "오류 표시", "반응형 레이아웃"],
    assignee: "implementation-engineer",
    status: "pending",
  },
  {
    workId: "work-goalboard-002",
    title: "Goal Board DnD 상태 전이 로그화",
    dod: ["상태 전이 기록", "차단 상태 원인 필드", "UI 표시"],
    assignee: "implementation-engineer",
    status: "pending",
  },
  {
    workId: "work-observe-003",
    title: "Sentry + OTel 클라이언트 관측 기본선 적용",
    dod: ["초기화 분리", "환경값 주입", "오류 캡처 검증"],
    assignee: "implementation-engineer",
    status: "pending",
  },
];

function parseArgs(argv) {
  const [command, ...rest] = argv;

  const parsed = {
    command,
    workdir: process.cwd(),
  };

  for (let i = 0; i < rest.length; i += 1) {
    const token = rest[i];

    if (!token) {
      continue;
    }

    if (token === "--workdir") {
      parsed.workdir = rest[i + 1] ? path.resolve(rest[i + 1]) : process.cwd();
      i += 1;
      continue;
    }

    if (token.startsWith("--workdir=")) {
      parsed.workdir = path.resolve(token.slice("--workdir=".length));
    }
  }

  return parsed;
}

function printUsage() {
  console.log("사용법:");
  console.log("  node scripts/agent-company-runtime.mjs init --workdir <path>");
  console.log("  node scripts/agent-company-runtime.mjs run --workdir <path>");
}

function getRuntimePaths(workdir) {
  const companyDir = path.join(workdir, ".agentCompany");

  return {
    workdir,
    companyDir,
    guidelinePath: path.join(companyDir, "AGENTS.md"),
    configPath: path.join(companyDir, "config.json"),
    tasksPath: path.join(companyDir, "tasks", "queue.json"),
    eventsPath: path.join(companyDir, "logs", "events.ndjson"),
    runtimeStatePath: path.join(companyDir, "state", "runtime.json"),
    liveStatePath: path.join(companyDir, "state", "live.json"),
  };
}

async function resolveGuidelineSourcePath() {
  const candidates = [
    process.env.AGENT_COMPANY_GUIDELINE_PATH,
    DEFAULT_GUIDELINE_PATH,
    FALLBACK_GUIDELINE_PATH,
  ].filter(Boolean);

  for (const candidate of candidates) {
    if (existsSync(candidate)) {
      return candidate;
    }
  }

  throw new Error(
    "AGENTS 가이드 원본 파일을 찾지 못했습니다. AGENT_COMPANY_GUIDELINE_PATH를 지정해 주세요.",
  );
}

async function ensureWorkspaceInitialized(workdir) {
  const paths = getRuntimePaths(workdir);

  await mkdir(paths.companyDir, { recursive: true });
  await mkdir(path.join(paths.companyDir, "logs"), { recursive: true });
  await mkdir(path.join(paths.companyDir, "state"), { recursive: true });
  await mkdir(path.join(paths.companyDir, "tasks"), { recursive: true });

  const guidelineSourcePath = await resolveGuidelineSourcePath();
  const guidelineContent = await readFile(guidelineSourcePath, "utf8");

  await writeFile(paths.guidelinePath, guidelineContent, "utf8");

  const config = {
    sourceGuidelinePath: guidelineSourcePath,
    createdAt: new Date().toISOString(),
    workdir,
    runtimeVersion: "1.0.0",
    stages: STAGES,
  };

  await writeFile(paths.configPath, `${JSON.stringify(config, null, 2)}\n`, "utf8");

  if (!existsSync(paths.tasksPath)) {
    await writeFile(paths.tasksPath, `${JSON.stringify(SAMPLE_TASKS, null, 2)}\n`, "utf8");
  }

  if (!existsSync(paths.eventsPath)) {
    await writeFile(paths.eventsPath, "", "utf8");
  }

  if (!existsSync(paths.runtimeStatePath)) {
    await writeFile(
      paths.runtimeStatePath,
      `${JSON.stringify(
        {
          status: "ready",
          updatedAt: new Date().toISOString(),
          activeWorkdir: workdir,
        },
        null,
        2,
      )}\n`,
      "utf8",
    );
  }

  if (!existsSync(paths.liveStatePath)) {
    await writeFile(
      paths.liveStatePath,
      `${JSON.stringify(
        {
          activeTask: null,
          lastEvent: null,
          recentEvents: [],
        },
        null,
        2,
      )}\n`,
      "utf8",
    );
  }

  return paths;
}

async function readTasks(tasksPath) {
  const raw = await readFile(tasksPath, "utf8");

  try {
    const tasks = JSON.parse(raw);
    return Array.isArray(tasks) ? tasks : [];
  } catch {
    return [];
  }
}

async function appendEvent(eventsPath, event) {
  await writeFile(eventsPath, `${JSON.stringify(event)}\n`, {
    encoding: "utf8",
    flag: "a",
  });
}

async function writeRuntimeState(runtimeStatePath, data) {
  await writeFile(runtimeStatePath, `${JSON.stringify(data, null, 2)}\n`, "utf8");
}

async function writeLiveState(liveStatePath, data) {
  await writeFile(liveStatePath, `${JSON.stringify(data, null, 2)}\n`, "utf8");
}

function isLlmEnabled() {
  return Boolean(process.env.OPENAI_API_KEY);
}

function resolveRoleFromAgent(agent) {
  if (!agent) {
    return "member";
  }

  if (agent in ROLE_BY_AGENT) {
    return ROLE_BY_AGENT[agent];
  }

  if (agent.includes("chief")) {
    return "chief";
  }

  if (agent.includes("lead")) {
    return "lead";
  }

  return "member";
}

function extractResponseText(payload) {
  if (!payload || typeof payload !== "object") {
    return "";
  }

  if ("output_text" in payload && typeof payload.output_text === "string") {
    return payload.output_text.trim();
  }

  if (!("output" in payload) || !Array.isArray(payload.output)) {
    return "";
  }

  for (const item of payload.output) {
    if (!item || typeof item !== "object" || !("content" in item)) {
      continue;
    }

    const content = item.content;

    if (!Array.isArray(content)) {
      continue;
    }

    for (const block of content) {
      if (
        block &&
        typeof block === "object" &&
        "type" in block &&
        block.type === "output_text" &&
        "text" in block &&
        typeof block.text === "string"
      ) {
        return block.text.trim();
      }
    }
  }

  return "";
}

async function generateStageMessageWithLlm({ guidelineExcerpt, task, stage, agent }) {
  if (!isLlmEnabled()) {
    return null;
  }

  const apiKey = process.env.OPENAI_API_KEY;
  if (!apiKey) {
    return null;
  }

  const controller = new AbortController();
  const timeoutId = setTimeout(() => {
    controller.abort();
  }, LLM_TIMEOUT_MS);

  const dodSummary = Array.isArray(task.dod) ? task.dod.join(", ") : "";
  const role = resolveRoleFromAgent(agent);
  const rolePrompt = ROLE_PROMPTS[role] ?? ROLE_PROMPTS.member;
  const stagePrompt = STAGE_PROMPTS[stage] ?? "";

  const systemPrompt = [
    "당신은 Virtual AI Agent Company의 실행 에이전트이다.",
    `role-prompt-version: ${ROLE_PROMPT_VERSION}`,
    rolePrompt,
    "반드시 한국어로 짧고 실행 가능한 진행 메시지 1문장만 작성한다.",
    "출력은 120자 이내, 불필요한 수식어 금지, 단계(stage)와 다음 행동이 드러나야 한다.",
    "민감정보/시크릿/API 키/개인정보는 절대 출력하지 않는다.",
  ].join(" ");

  const userPrompt = [
    `stage: ${stage}`,
    `stage-intent: ${stagePrompt}`,
    `role: ${role}`,
    `agent: ${agent}`,
    `work-id: ${task.workId}`,
    `title: ${task.title}`,
    `dod: ${dodSummary}`,
    "guideline excerpt:",
    guidelineExcerpt,
  ].join("\n");

  try {
    const response = await fetch(OPENAI_RESPONSES_URL, {
      method: "POST",
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${apiKey}`,
      },
      body: JSON.stringify({
        model: OPENAI_MODEL,
        temperature: 0.3,
        max_output_tokens: 120,
        input: [
          {
            role: "system",
            content: [{ type: "input_text", text: systemPrompt }],
          },
          {
            role: "user",
            content: [{ type: "input_text", text: userPrompt }],
          },
        ],
      }),
      signal: controller.signal,
    });

    if (!response.ok) {
      return null;
    }

    const payload = await response.json();
    const text = extractResponseText(payload);
    if (!text) {
      return null;
    }

    return text.slice(0, 120);
  } catch {
    return null;
  } finally {
    clearTimeout(timeoutId);
  }
}

async function runAgentLoop(workdir) {
  const paths = await ensureWorkspaceInitialized(workdir);
  let tasks = await readTasks(paths.tasksPath);
  const guidelineContent = await readFile(paths.guidelinePath, "utf8");
  const guidelineExcerpt = guidelineContent.slice(0, 2500);

  if (tasks.length === 0) {
    tasks = SAMPLE_TASKS.map((task) => ({ ...task }));
    await writeFile(paths.tasksPath, `${JSON.stringify(tasks, null, 2)}\n`, "utf8");
  }

  const runtime = {
    status: "running",
    startedAt: new Date().toISOString(),
    updatedAt: new Date().toISOString(),
    activeWorkdir: workdir,
    guidelinePath: paths.guidelinePath,
    processedEvents: 0,
    pid: process.pid,
    llmEnabled: isLlmEnabled(),
    llmModel: OPENAI_MODEL,
    rolePromptVersion: ROLE_PROMPT_VERSION,
  };

  await writeRuntimeState(paths.runtimeStatePath, runtime);

  let taskIndex = 0;
  let stageIndex = 0;
  const recentEvents = [];

  console.log(`[agent-company] workdir: ${workdir}`);
  console.log(`[agent-company] guideline: ${paths.guidelinePath}`);
  console.log(
    `[agent-company] mode: ${runtime.llmEnabled ? `llm:${runtime.llmModel}` : "simulation"}`,
  );
  console.log("[agent-company] 실시간 에이전트 루프 시작 (종료: Ctrl+C)");

  const stop = async (reason) => {
    runtime.status = "stopped";
    runtime.updatedAt = new Date().toISOString();
    runtime.stoppedAt = new Date().toISOString();
    runtime.reason = reason;

    await writeRuntimeState(paths.runtimeStatePath, runtime);
    console.log(`[agent-company] 종료: ${reason}`);
    process.exit(0);
  };

  process.on("SIGINT", async () => {
    await stop("SIGINT");
  });

  process.on("SIGTERM", async () => {
    await stop("SIGTERM");
  });

  setInterval(async () => {
    try {
      const now = new Date().toISOString();

      const activeTask = tasks[taskIndex] ?? null;

      if (!activeTask) {
        const idleEvent = {
          timestamp: now,
          level: "info",
          stage: "IDLE",
          agent: "chief-integration",
          workId: "-",
          message: "처리할 작업이 없어 대기 중입니다.",
        };

        runtime.processedEvents += 1;
        runtime.updatedAt = now;

        recentEvents.unshift(idleEvent);
        recentEvents.splice(20);

        await appendEvent(paths.eventsPath, idleEvent);
        await writeRuntimeState(paths.runtimeStatePath, runtime);
        await writeLiveState(paths.liveStatePath, {
          activeTask: null,
          lastEvent: idleEvent,
          recentEvents,
        });

        console.log(`[${idleEvent.timestamp}] [${idleEvent.agent}] ${idleEvent.message}`);
        return;
      }

      const stage = STAGES[stageIndex];
      const agent = AGENT_BY_STAGE[stage];

      if (stage === "PLAN") {
        activeTask.status = "planning";
      }
      if (stage === "WORK") {
        activeTask.status = "working";
      }
      if (stage === "REVIEW") {
        activeTask.status = "reviewing";
      }
      if (stage === "COMPOUND") {
        activeTask.status = "done";
      }

      let message = `${activeTask.workId} ${stage} 단계 진행`;
      let source = "template";

      if (runtime.llmEnabled) {
        const llmMessage = await generateStageMessageWithLlm({
          guidelineExcerpt,
          task: activeTask,
          stage,
          agent,
        });

        if (llmMessage) {
          message = llmMessage;
          source = "llm";
        }
      }

      const event = {
        timestamp: now,
        level: stage === "REVIEW" ? "warning" : "info",
        stage,
        agent,
        workId: activeTask.workId,
        title: activeTask.title,
        message,
        source,
      };

      runtime.processedEvents += 1;
      runtime.updatedAt = now;

      recentEvents.unshift(event);
      recentEvents.splice(20);

      await appendEvent(paths.eventsPath, event);
      await writeFile(paths.tasksPath, `${JSON.stringify(tasks, null, 2)}\n`, "utf8");
      await writeRuntimeState(paths.runtimeStatePath, runtime);
      await writeLiveState(paths.liveStatePath, {
        activeTask,
        lastEvent: event,
        recentEvents,
      });

      console.log(`[${event.timestamp}] [${event.agent}] ${event.message}`);

      if (stageIndex >= STAGES.length - 1) {
        stageIndex = 0;
        taskIndex += 1;

        if (taskIndex >= tasks.length) {
          taskIndex = 0;
          tasks = tasks.map((task) => ({ ...task, status: "pending" }));
        }
      } else {
        stageIndex += 1;
      }
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      console.error(`[agent-company] 루프 오류: ${message}`);
    }
  }, LOOP_INTERVAL_MS);
}

async function main() {
  const parsed = parseArgs(process.argv.slice(2));

  if (!parsed.command || !["init", "run"].includes(parsed.command)) {
    printUsage();
    process.exit(1);
  }

  const workdir = path.resolve(parsed.workdir);

  if (parsed.command === "init") {
    const paths = await ensureWorkspaceInitialized(workdir);

    console.log("[agent-company] 초기화 완료");
    console.log(`[agent-company] workdir: ${workdir}`);
    console.log(`[agent-company] companyDir: ${paths.companyDir}`);
    console.log(`[agent-company] guideline: ${paths.guidelinePath}`);
    return;
  }

  await runAgentLoop(workdir);
}

main().catch((error) => {
  const message = error instanceof Error ? error.message : String(error);
  console.error(`[agent-company] 실패: ${message}`);
  process.exit(1);
});
