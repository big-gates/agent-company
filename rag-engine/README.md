# RAG Engine

`knowledge-base/`를 인덱싱하고 하이브리드 검색(Dense + BM25 RRF)을 제공하는 로컬 RAG 파이프라인.

## 빠른 시작

```bash
# 1. 환경 설정
cp rag-engine/.env.example rag-engine/.env
# 기본값은 결정성 모드(컨텍스트 헤더 CLI fallback 비활성)입니다.
# 필요 시 API 키 또는 provider override를 설정

# 2. 의존성 설치
cd rag-engine && uv sync

# 3. 전체 인덱싱
uv run --project rag-engine rag-engine/cli.py ingest

# 4. 검색
uv run --project rag-engine rag-engine/cli.py search "Chief 의사결정 범위"

# 5. 상태 확인
uv run --project rag-engine rag-engine/cli.py status
```

번들(`agent-company-local`)에서 직접 실행할 때:

```bash
# 번들 루트에서 실행
uv sync --project ./rag-engine --frozen
RAG_ENGINE_DATA_DIR=/abs/path/to/workdir/.agentCompany/rag-engine-data \
  uv run --project ./rag-engine ./rag-engine/cli.py ingest
```

`cd rag-engine` 후에는 `--project rag-engine rag-engine/cli.py` 형태가 아니라
아래처럼 실행해야 한다:

```bash
cd rag-engine
uv sync --frozen
uv run cli.py ingest
uv run cli.py status
```

## CLI 명령어

```bash
# 전체 인덱싱
uv run --project rag-engine rag-engine/cli.py ingest

# 특정 도메인만 재인덱싱
uv run --project rag-engine rag-engine/cli.py ingest --domain agents

# 저메모리 재인덱싱 (BM25 전용)
uv run --project rag-engine rag-engine/cli.py ingest --mode sparse

# hybrid 재인덱싱 (기본값, Dense + BM25)
uv run --project rag-engine rag-engine/cli.py ingest --mode hybrid

# 파일 탐색만 (실제 인덱싱 없음)
uv run --project rag-engine rag-engine/cli.py ingest --dry-run

# 일반 검색
uv run --project rag-engine rag-engine/cli.py search "쿼리"

# BM25(sparse) 전용 검색
uv run --project rag-engine rag-engine/cli.py search --mode sparse "쿼리"

# 역할+단계 기반 검색
uv run --project rag-engine rag-engine/cli.py search --role chief --stage plan "권한 위임"

# 인덱스 상태
uv run --project rag-engine rag-engine/cli.py status
```

## 임베딩 프로바이더 우선순위

1. **OpenAI** `text-embedding-3-small` — `OPENAI_API_KEY`
2. **Gemini** `text-embedding-004` — `GEMINI_API_KEY` 또는 `GOOGLE_API_KEY`
3. **로컬** `BAAI/bge-m3` — 폴백 (`uv sync --extra local`)

## 컨텍스트 헤더

기본값은 **API 키 기반 감지만 사용**하며, 우선순위는 다음과 같다.

1. `OPENAI_API_KEY` → `openai-api`
2. `ANTHROPIC_API_KEY` → `anthropic-api`
3. `GEMINI_API_KEY`/`GOOGLE_API_KEY` → `gemini-api`
4. 키가 없으면 `none` (헤더 비활성)

CLI fallback(`openai-cli/anthropic-cli/gemini-cli`)은 기본 비활성이고,
`RAG_ENGINE_ENABLE_LLM_CLI_FALLBACK=1`일 때만 감지한다.

provider를 강제로 고정하려면:

```bash
RAG_ENGINE_CONTEXT_HEADER_PROVIDER=openai-api
# 허용값: auto|none|openai-api|anthropic-api|gemini-api|openai-cli|anthropic-cli|gemini-cli
```

CLI 경로를 고정하려면(선택):

```bash
RAG_ENGINE_CODEX_BIN=/abs/path/to/codex
RAG_ENGINE_CLAUDE_BIN=/abs/path/to/claude
RAG_ENGINE_GEMINI_BIN=/abs/path/to/gemini
```

## HF_TOKEN 권장

임베딩이 `local`로 떨어질 때 `HF_TOKEN`(또는 `HUGGINGFACE_HUB_TOKEN`)이 없으면
Hugging Face Hub 비인증 요청으로 초기 다운로드/인덱싱 속도가 느려질 수 있다.

```bash
export HF_TOKEN=<token>
```

토큰 누락을 CI 실패로 강제하려면:

```bash
RAG_ENGINE_REQUIRE_HF_TOKEN=1 \
uv run --project rag-engine rag-engine/cli.py ingest --domain technical
```

## 스토리지

| 구성 요소 | 위치 |
|----------|------|
| 벡터 인덱스 | `rag-engine/data/.chroma/` |
| BM25 인덱스 | `rag-engine/data/bm25_index.pkl` |

`data/`는 `.gitignore`에 포함되어 커밋되지 않는다.

## 경로 오버라이드(배포/멀티 사용자)

- `RAG_ENGINE_DATA_DIR`: 인덱스 저장 경로 오버라이드
- `RAG_ENGINE_KB_ROOT`: 인덱싱 대상 `knowledge-base/` 루트 오버라이드
- `RAG_ENGINE_CONFIG_DIR`: `_rag-config/` 경로 오버라이드 (기본: `$RAG_ENGINE_KB_ROOT/_rag-config`)
- `RAG_ENGINE_REQUIRE_HF_TOKEN`: 로컬 임베딩 시 HF 토큰 필수화 (기본 `0`)

예시(사용자 workdir별 분리):

```bash
RAG_ENGINE_DATA_DIR=/path/to/workdir/.agentCompany/rag-engine-data \
uv run --project rag-engine rag-engine/cli.py ingest
```
