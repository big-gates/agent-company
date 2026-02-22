# RAG Engine

`knowledge-base/`를 인덱싱하고 하이브리드 검색(Dense + BM25 RRF)을 제공하는 로컬 RAG 파이프라인.

## 빠른 시작

```bash
# 1. 환경 설정
cp rag-engine/.env.example rag-engine/.env
# .env에서 ANTHROPIC_API_KEY, GEMINI_API_KEY, OPENAI_API_KEY 중 하나 이상 설정

# 2. 의존성 설치
cd rag-engine && uv sync

# 3. 전체 인덱싱
uv run --project rag-engine rag-engine/cli.py ingest

# 4. 검색
uv run --project rag-engine rag-engine/cli.py search "Chief 의사결정 범위"

# 5. 상태 확인
uv run --project rag-engine rag-engine/cli.py status
```

## CLI 명령어

```bash
# 전체 인덱싱
uv run --project rag-engine rag-engine/cli.py ingest

# 특정 도메인만 재인덱싱
uv run --project rag-engine rag-engine/cli.py ingest --domain agents

# 파일 탐색만 (실제 인덱싱 없음)
uv run --project rag-engine rag-engine/cli.py ingest --dry-run

# 일반 검색
uv run --project rag-engine rag-engine/cli.py search "쿼리"

# 역할+단계 기반 검색
uv run --project rag-engine rag-engine/cli.py search --role chief --stage plan "권한 위임"

# 인덱스 상태
uv run --project rag-engine rag-engine/cli.py status
```

## 임베딩 프로바이더 우선순위

1. **Gemini** `text-embedding-004` — `GEMINI_API_KEY` 또는 `GOOGLE_API_KEY`
2. **OpenAI** `text-embedding-3-small` — `OPENAI_API_KEY`
3. **로컬** `paraphrase-multilingual-mpnet-base-v2` — 폴백 (`uv sync --extra local`)

## 컨텍스트 헤더

`ANTHROPIC_API_KEY` 설정 시 각 청크에 Anthropic Contextual Retrieval 방식의
컨텍스트 헤더를 자동 생성한다. 없으면 헤더 없이 인덱싱.

## 스토리지

| 구성 요소 | 위치 |
|----------|------|
| 벡터 인덱스 | `rag-engine/data/.chroma/` |
| BM25 인덱스 | `rag-engine/data/bm25_index.pkl` |

`data/`는 `.gitignore`에 포함되어 커밋되지 않는다.
