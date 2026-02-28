# 빌드 및 배포

## 빌드 파이프라인

```mermaid
flowchart LR
    SRC["소스 코드"]
    WEB["npm run build<br/>web/dist/"]
    RUST["cargo build --release<br/>mcp-server 바이너리"]
    EMBED["knowledge-base/<br/>rag-agent-core/<br/>바이너리 내장"]
    PKG["배포 패키지<br/>바이너리 + dist/"]
    DEPLOY["사용자 머신<br/>실행"]

    SRC --> WEB
    SRC --> RUST
    WEB --> PKG
    RUST --> PKG
    EMBED --> RUST
    PKG --> DEPLOY
```

## 빌드 순서

### 1. 웹 프론트엔드 빌드

```bash
cd web
npm install
npm run build
# 산출물: web/dist/
```

### 2. Rust 서버 빌드

```bash
cd mcp-server
cargo build --release
# 산출물: target/release/mcp-server (또는 agent-company)
```

바이너리에 자동 내장되는 파일:
- `knowledge-base/` — RAG 지식 베이스 전체
- `rag-agent-core/` — RAG 컨텍스트 모델

### 3. 배포 패키지 구성

```
배포 패키지/
├── agent-company          # Rust 바이너리
├── web/dist/              # 프론트엔드 정적 파일
└── scripts/
    ├── run-local.sh       # 실행 스크립트
    └── reindex-rag.sh     # RAG 재인덱싱 스크립트
```

## 배포 환경 초기화

바이너리를 처음 실행하면 `init_workspace`가 호출되어:

1. `{workdir}/.agentCompany/` 디렉토리 생성
2. 바이너리에 내장된 `knowledge-base/`를 `{workdir}/.agentCompany/knowledge-base/`로 추출
3. 바이너리에 내장된 `rag-agent-core/`를 `{workdir}/.agentCompany/rag-agent-core/`로 추출
4. `AGENTS.md`를 `{workdir}/.agentCompany/AGENTS.md`로 복사
5. RAG 재인덱싱 트리거 (설정에 따라)

### CRITICAL: 경로 규칙

> AGENTS.md §2-1 — 절대 위반 금지

| 소스 (바이너리 내장) | 추출 대상 경로 |
|---|---|
| `knowledge-base/` | `{workdir}/.agentCompany/knowledge-base/` |
| `rag-agent-core/` | `{workdir}/.agentCompany/rag-agent-core/` |

다른 이름(예: `docs/`)으로 추출하는 것은 **절대 금지**입니다.

## 실행

```bash
# 직접 실행
./agent-company

# 스크립트 사용
scripts/run-local.sh

# 환경변수 설정
AGENT_COMPANY_API_PORT=8080 ./agent-company
```

## 필수 외부 도구

배포 환경에서도 다음 도구가 필요합니다:

| 도구 | 용도 | 설치 |
|---|---|---|
| `uv` | RAG 엔진 실행 | `curl -LsSf https://astral.sh/uv/install.sh \| sh` |
| `claude` | Claude 에이전트 | `npm install -g @anthropic-ai/claude-code` |
| `gemini` (선택) | Gemini 에이전트 | `npm install -g @anthropic-ai/gemini-code` |
| `codex` (선택) | Codex 에이전트 | `npm install -g @openai/codex` |
