# MCP Server (Rust)

`web/scripts` 기반 런타임/API 서버를 Rust로 마이그레이션한 프로젝트다.

## 실행

```bash
cd mcp-server
cargo run
```

웹까지 같이 실행(개발용):

```bash
cd mcp-server
cargo run -- --with-web
```

`web/dist`가 존재하면 정적 UI를 API 서버가 같은 포트에서 함께 서빙한다.
예: `http://127.0.0.1:4070`

기본 주소:

- HTTP: `http://127.0.0.1:4070`
- WebSocket: `ws://127.0.0.1:4070/ws/runtime`

## API

- `GET /api/runtime/health`
- `GET /api/runtime/status?workdir=/abs/path`
- `GET /api/runtime/providers`
- `POST /api/runtime/init`
- `POST /api/runtime/start`
- `POST /api/runtime/stop`
- `POST /api/runtime/command`

요청 본문 예시 (`init`/`start`):

```json
{
  "workdir": "/path/to/workdir"
}
```

명령 실행 요청 본문 예시 (`command`):

```json
{
  "workdir": "/path/to/workdir",
  "agent": "agent-uuid-or-role-id",
  "provider": "codex",
  "language": "Korean",
  "command": "버그 원인 분석해줘"
}
```

`language`를 지정하면 `command`(프롬프트 모드) 실행 시 응답 언어 지시문이 자동으로 덧붙는다.
`command`는 기본적으로 프롬프트 문자열로 전달되며, `args:` 접두어를 쓰면 CLI 인자를 직접 전달한다.
(`args:` 모드에서는 `language` 지시문이 자동 추가되지 않는다.)

```json
{
  "workdir": "/path/to/workdir",
  "agent": "agent-uuid-or-role-id",
  "provider": "claude",
  "language": "English",
  "command": "args: --help"
}
```

`providers` 응답 예시:

```json
{
  "providers": [
    {
      "provider": "codex",
      "binary": "codex",
      "installed": true,
      "creatable": true
    },
    {
      "provider": "gemini",
      "binary": "gemini",
      "installed": false,
      "creatable": false,
      "reason": "`gemini` CLI가 PATH에서 발견되지 않아 생성이 비활성화됩니다."
    }
  ]
}
```

## WebSocket

- 경로: `/ws/runtime`
- 구독 메시지:

```json
{
  "type": "runtime:subscribe",
  "requestId": "req-123",
  "payload": {
    "workdir": "/path/to/workdir"
  }
}
```

서버 이벤트는 envelope 형식을 따른다.

- `runtime:connected`
- `runtime:subscribed`
- `runtime:snapshot`
- `runtime:log`
- `runtime:agent_stream`
- `runtime:error`

## 환경 변수

- `AGENT_COMPANY_API_HOST` (기본: `127.0.0.1`)
- `AGENT_COMPANY_API_PORT` (기본: `4070`)
- `AGENT_COMPANY_WEB_DEV_DIR` (`--with-web` 사용 시, 기본: `../web`)
- `AGENT_COMPANY_WEB_DEV_HOST` (`--with-web` 사용 시, 기본: `127.0.0.1`)
- `AGENT_COMPANY_WEB_DEV_PORT` (`--with-web` 사용 시, 기본: `5173`)
- `AGENT_COMPANY_WEB_DIST_DIR` (선택, 정적 웹 번들 경로. 기본 탐색: `web/dist` 또는 `../web/dist`)
- `AGENT_COMPANY_RAG_ENGINE_ROOT` (선택, 자동 RAG 재인덱싱용 `rag-engine` 루트)
- `AGENT_COMPANY_RAG_REINDEX_ON_INIT` (기본: `true`, `POST /api/runtime/init` 시 workdir별 RAG 인덱스 백그라운드 실행)
- `AGENT_COMPANY_RAG_REINDEX_MODE` (기본: `sparse`, `sparse|hybrid`. `sparse`는 BM25만 재인덱싱해 메모리 사용을 낮추고, `hybrid`는 Dense+BM25를 재인덱싱)
- `AGENT_COMPANY_RAG_BM25_FIRST` (기본: `true`, runtime RAG 검색 시 `sparse(BM25)` 우선, 결과 없을 때만 `hybrid(Dense+BM25)` 폴백)
- `AGENT_COMPANY_MAX_READJUST_DEPTH` (기본: `3`, `WORK` 실패 시 자동 readjust 연쇄 생성 최대 깊이. `0`이면 자동 readjust 비활성)
- `AGENT_COMPANY_LOOP_INTERVAL_MS` (기본: `1500`)
- `AGENT_COMPANY_RUNTIME_AUTO_EXECUTE` (기본: `true`, `false`면 stage 자동 CLI 실행 비활성화)
- `AGENT_COMPANY_RUNTIME_AUTO_EXECUTE_STAGES` (선택, 쉼표 구분 stage 목록. 예: `WORK,REVIEW`. 미지정 시 `PLAN,WORK,REVIEW,COMPOUND`)
- `AGENT_COMPANY_USER_APPROVAL_TOKEN` (선택, 설정 시 `POST /api/runtime/approval/user` 토큰 검증 강제)
- `AGENT_COMPANY_WS_HEARTBEAT_INTERVAL_MS` (기본: `15000`)
- `AGENT_COMPANY_WS_IDLE_TIMEOUT_MS` (기본: `90000`)
- `AGENT_COMPANY_GUIDELINE_PATH` (선택, 미지정 시 `AGENTS.md` 자동 탐색)
- `OPENAI_API_KEY` (설정 시 LLM 모드)
- `AGENT_COMPANY_LLM_MODEL` (기본: `gpt-4.1-mini`)
- `AGENT_COMPANY_OPENAI_BASE_URL` (기본: `https://api.openai.com/v1/responses`)
- `AGENT_COMPANY_LLM_TIMEOUT_MS` (기본: `8000`)

런타임 실행 정책(`cliTimeoutMs`, `directiveAutoApprove`, provider별 `extraArgs`)은 환경변수가 아니라 `/api/runtime/settings`(Dashboard Execution Settings)에서 설정/영속화한다.

## 검증

```bash
./scripts/quality-gate.sh
```

최초 1회(로컬):

```bash
rustup component add rustfmt clippy
```

`quality-gate.sh`는 아래를 순서대로 강제한다.

- `cargo fmt --all -- --check`
- `cargo check --workspace --all-targets --all-features`
- `cargo clippy --workspace --all-targets --all-features -- -D warnings -D clippy::unwrap_used -D clippy::expect_used -D clippy::panic -D clippy::await_holding_lock`
- `cargo test --workspace --all-targets --all-features`

추가로 크레이트 루트(`src/main.rs`)에서 `unwrap/expect/panic/await_holding_lock` lint를 `deny`로 강제한다.
PR/Push에서는 `.github/workflows/mcp-server-quality-gate.yml`이 동일 품질 게이트를 실행한다.
