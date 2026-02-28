# 문제 해결 가이드

## 포트 충돌

### 증상
서버 시작 시 `Address already in use` 오류

### 해결
```bash
# 4070 포트 사용 프로세스 확인
lsof -i :4070

# 5173 포트 사용 프로세스 확인 (개발 모드)
lsof -i :5173

# 다른 포트 사용
AGENT_COMPANY_API_PORT=8080 cargo run -- --with-web
```

## RAG 엔진 오류

### uv가 설치되지 않음

```
ERROR: uv command not found
```

```bash
# uv 설치
curl -LsSf https://astral.sh/uv/install.sh | sh

# 확인
uv --version
```

### ChromaDB 인덱싱 실패

```
ERROR: Failed to ingest documents
```

```bash
# 의존성 재설치
cd rag-engine && uv sync

# 인덱스 초기화 후 재인덱싱
rm -rf data/.chroma data/bm25_index.pkl
uv run --project rag-engine rag-engine/cli.py ingest
```

### 임베딩 API 키 누락

RAG 검색이 작동하지 않을 때:

```bash
# 환경변수 설정 (둘 중 하나)
export GOOGLE_API_KEY="your-key"    # Gemini 임베딩
export OPENAI_API_KEY="your-key"    # OpenAI 임베딩

# 또는 API 키 없이 로컬 임베딩 사용 (자동 폴백)
```

## 에이전트 CLI 관련

### CLI가 설치되지 않음

```
ERROR: claude/gemini/codex command not found
```

```bash
# 설치 확인
which claude
which gemini
which codex

# Claude 설치
npm install -g @anthropic-ai/claude-code

# 설치 경로가 PATH에 있는지 확인
echo $PATH
```

### CLI 실행 시 권한 오류

Claude CLI가 권한 프롬프트에서 멈추는 경우:

`~/.agentCompany/settings.json`에서 확인:
```json
{
  "claudeExtraArgs": "-p --dangerously-skip-permissions"
}
```

## 사이클 진행 중단

### 승인 대기에서 멈춤

사이클이 특정 단계에서 진행되지 않을 때:

1. `directive_auto_approve` 확인:
```json
// ~/.agentCompany/settings.json
{ "directiveAutoApprove": true }
```

2. 수동 승인이 필요한 경우 대시보드에서 승인 버튼 클릭

### Chief 에이전트가 없음

대시보드에 "현재 chief가 없어 Directive가 실행되지 않습니다." 메시지:

- `AGENTS.md`에 전결 매트릭스 섹션(`### 4-1)`, `### 4-2)`)이 있는지 확인
- 워크스페이스를 재초기화 (`reset: true`)

### PLAN 실패 (execution-plan.md 미생성)

- PLAN 단계가 자동 재시도됩니다 (기본 max_attempts=2)
- 재시도 후에도 실패하면 에러 로그 확인:
  ```bash
  cat {workdir}/.agentCompany/logs/metrics.ndjson | tail -20
  ```

## WebSocket 연결

### 연결 끊김

```
WebSocket connection failed
```

- 서버가 실행 중인지 확인: `curl http://127.0.0.1:4070/api/runtime/health`
- 브라우저 개발자 도구 → Network → WS 탭에서 연결 상태 확인
- CORS 문제가 아닌지 확인 (개발 모드에서는 Vite 프록시 사용)

### 이벤트가 수신되지 않음

WebSocket 구독이 올바른지 확인:
```json
{
  "type": "runtime:subscribe",
  "requestId": "req-1234",
  "payload": { "workdir": "/path/to/workdir" }
}
```

## 런타임 상태 확인

```bash
# 서버 상태
curl http://127.0.0.1:4070/api/runtime/health

# 런타임 상태
curl "http://127.0.0.1:4070/api/runtime/status?workdir=/path/to/workdir"

# 에이전트 목록
curl "http://127.0.0.1:4070/api/runtime/org-chart?workdir=/path/to/workdir"

# 경험 통계
curl "http://127.0.0.1:4070/api/runtime/experience-stats?workdir=/path/to/workdir"
```

## 로그 확인

```bash
# 런타임 메트릭
cat {workdir}/.agentCompany/logs/metrics.ndjson | tail -50

# 경험 에피소드
ls {workdir}/.agentCompany/experience/

# 프로젝트 컨텍스트
cat {workdir}/.agentCompany/project-context.json | python3 -m json.tool
```
