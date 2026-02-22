# Virtual AI Agent Company Web

프론트엔드 앱 루트 디렉터리이다.

## 기술 스택

- React 19.2
- Vite 7
- React Router 7
- TanStack Query v5
- Zustand + Immer
- React Hook Form + Zod
- dnd-kit
- OpenTelemetry Web + Sentry

## 실행

```bash
npm install
npm run dev
```

## 빌드

```bash
npm run build
```

## Design Token CSS 동기화

웹 앱은 `src/app/styles/material3.css`를 로컬 경로로 import한다.
이 파일을 저장소에 포함해 `web` 단독 패키징에서도 빌드가 가능하도록 유지한다.
토큰 변경 후 최신 산출물을 반영하려면 아래 명령을 실행한다.

```bash
npm run sync:designsystem-css
```

## 주요 경로

- `src/app`: 전역 초기화, 라우팅, 프로바이더
- `src/features`: 도메인 기능 단위 모듈
- `src/shared`: 공용 API/유틸/UI/상태 헬퍼

## Workdir Runtime

워킹 디렉토리를 지정하면 해당 경로에 `.agentCompany`를 만들고,
`AGENT_COMPANY_GUIDELINE_PATH`(미지정 시 `AGENTS.md` 자동 탐색)의 내용을 복사해
`/path/to/your/workdir/.agentCompany/AGENTS.md`를 런타임 기준 문서로 사용한다.

```bash
# 1) 워킹 디렉토리 초기화
npm run company:init -- --workdir /path/to/your/workdir

# 2) 실시간 에이전트 루프 실행
npm run company:run -- --workdir /path/to/your/workdir
```

생성 경로 예시:

- `/path/to/your/workdir/.agentCompany/.gitignore`
- `/path/to/your/workdir/.agentCompany/AGENTS.md`
- `/path/to/your/workdir/.agentCompany/tasks/queue.json`
- `/path/to/your/workdir/.agentCompany/logs/events.ndjson`
- `/path/to/your/workdir/.agentCompany/state/runtime.json`

웹 대시보드에서 워킹 디렉토리를 설정/제어하려면 API 서버를 함께 실행한다.

```bash
# 터미널 1: Rust MCP API 서버
cd ../mcp-server
cargo run

# 터미널 2: 웹 앱
npm run dev
```

단일 명령으로 API+Web 동시 실행:

```bash
cd ../mcp-server
cargo run -- --with-web
```

옵션 환경 변수:

- `AGENT_COMPANY_API_PORT` (기본: `4070`)
- `AGENT_COMPANY_API_HOST` (기본: `127.0.0.1`)
- `AGENT_COMPANY_RUNTIME_AUTO_EXECUTE` (기본: `true`, `false`면 WORK 단계 자동 CLI 실행 비활성화)
- `VITE_RUNTIME_API_BASE_URL` (기본: `http://127.0.0.1:4070`)
- `VITE_RUNTIME_WS_URL` (기본: `ws://127.0.0.1:4070/ws/runtime`)

실제 LLM 모드(선택):

- `OPENAI_API_KEY` 설정 시 런타임 이벤트 메시지를 실시간 생성한다.
- `AGENT_COMPANY_LLM_MODEL` (기본: `gpt-4.1-mini`)
- `AGENT_COMPANY_OPENAI_BASE_URL` (기본: `https://api.openai.com/v1/responses`)
- `AGENT_COMPANY_LLM_TIMEOUT_MS` (기본: `8000`)

LLM 품질 강화:

- 런타임은 `chief/lead/member` 역할별 분리 프롬프트를 사용한다.
- 단계(`PLAN/WORK/REVIEW/COMPOUND`)별 의도 프롬프트를 결합해 메시지를 생성한다.

에이전트 카드의 `직접 명령 하사(💬)`로 `codex/gemini/claude` CLI 명령을 전송하면,
실행은 `provider` 기준으로 수행되고 스트림은 생성된 `agent.id` 기준으로 라우팅된다.
즉, Web에서 만든 에이전트마다 독립 터미널 출력(`runtime:agent_stream`)을 실시간으로 볼 수 있다.
